//! Joints: where panels meet, and what is cut into each so they hold together.
//!
//! The document says what the user drew: plain outlines, placed in space so
//! that panels touch without overlapping. This module finds each place where
//! one panel's edge ends against another's face, decides how the two are
//! joined, and reshapes both flat outlines to suit. Nothing is cut in 3D.
//!
//! In a finger joint the panel that ends against the other grows tabs one
//! thickness long, and the other loses notches to match, so the fingers of
//! each fill the gaps of the other. The panel that carries on to the corner
//! keeps the corner itself.

use crate::id::{EntityId, PanelId};
use crate::model::{Document, FEWEST_FINGERS, Fit, JointKind, ThicknessSide};
use crate::outline::{Outline, outline, traced};
use crate::rect::{Rect, Side, rect_of};
use serde::Serialize;

/// Lengths closer than this, in millimeters, count as equal.
const TOLERANCE: f64 = 1e-6;
/// A finger is this many material thicknesses wide unless the joint says otherwise.
pub const FINGER_WIDTH_IN_THICKNESSES: f64 = 3.0;

/// Why a panel is too narrow to joint.
pub const NARROW_RULE: &str = "under twice the material thickness";

/// How two panels meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Meeting {
    /// Both end at a shared outside corner.
    Corner,
    /// One ends against the face of the other, away from its edges.
    Tee,
    /// Each carries on through the other.
    Cross,
}

/// How a joint is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Made {
    /// Fingers on each panel interleave along a corner.
    Finger,
    /// Tabs on the panel that ends go through slots in the other.
    TabSlot,
    /// Each panel is slotted half way, one from each side, and they slide together.
    HalfLap,
    /// Nothing is cut: the panels meet flat, to be glued.
    Butt,
}

/// A place where two panels meet, and how they are joined there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JointView {
    /// The panel whose edge ends against the other, then the other. Where they
    /// cross, the panel slotted from above, then the one slotted from below.
    pub panels: [PanelId; 2],
    pub names: [String; 2],
    /// The edge of each panel's outline that lies along the joint.
    pub edges: [Option<EntityId>; 2],
    pub meeting: Meeting,
    /// The joint as it is made. Asked to be jointed, a corner gets fingers and
    /// a tee gets tabs and slots; a joint that cannot be cut is made as a butt joint.
    pub kind: Made,
    /// Whether the user has chosen this joint's settings, or they are the app's.
    pub chosen: bool,
    /// The ends of the line the panels meet along, in space.
    pub line: [[f64; 3]; 2],
    /// How long that line is.
    pub length: f64,
    /// The angle between the two panels, in degrees, measured inside the
    /// corner: 90 unless the panels are turned to each other.
    pub angle: f64,
    /// How many fingers there are, counting both panels', and how wide each is.
    pub finger_count: u32,
    pub finger_width: f64,
    /// The finger width and count the user asked for, where they asked.
    pub asked_width: Option<f64>,
    pub asked_count: Option<u32>,
    /// How tightly it goes together.
    pub fit: Fit,
    /// Why the joint could not be made as asked, if it could not.
    pub problem: Option<String>,
}

/// Every panel's outline with its joints cut, and the joints themselves.
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    /// One entry per panel, in the document's order.
    pub outlines: Vec<(PanelId, Result<Outline, String>)>,
    pub joints: Vec<JointView>,
    /// The names of panels that meet others but are too narrow to joint.
    pub too_narrow: Vec<String>,
}

impl Built {
    /// A panel's outline with its joints cut.
    pub fn outline(&self, panel: PanelId) -> Option<&Result<Outline, String>> {
        self.outlines.iter().find(|(id, _)| *id == panel).map(|(_, o)| o)
    }
}

/// The space a panel fills, as its lowest and highest corners, if it is a
/// rectangle squared up with the world's axes.
pub fn space_of(document: &Document, panel: PanelId) -> Option<([f64; 3], [f64; 3])> {
    slab(document, panel).map(|s| (s.lo, s.hi))
}

/// The space a panel fills, the world axis its thickness runs along, and how
/// thick it is, if it is a rectangle squared up with the world's axes.
pub fn solid_of(document: &Document, panel: PanelId) -> Option<Solid> {
    slab(document, panel).map(|s| Solid { lo: s.lo, hi: s.hi, normal: s.normal, thickness: s.thickness })
}

/// A panel as a block of material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Solid {
    pub lo: [f64; 3],
    pub hi: [f64; 3],
    /// 0, 1 or 2: the world axis its thickness runs along.
    pub normal: usize,
    pub thickness: f64,
}

/// One straight side of a panel's outline that a joint can be cut into: a
/// drawn line squared up with the panel's own x and y.
#[derive(Debug, Clone, Copy)]
struct Edge {
    id: EntityId,
    /// Which way it faces. On a rectangle this is which side it is; on any
    /// other outline several edges may face the same way.
    side: Side,
}

/// The panel's own axis a side runs along: 0 for its x, 1 for its y.
fn runs_along(side: Side) -> usize {
    match side {
        Side::MinY | Side::MaxY => 0,
        Side::MinX | Side::MaxX => 1,
    }
}

/// How a panel that stands upright runs, seen from above: its own y is
/// straight up, and its own x and its thickness lie flat.
#[derive(Debug, Clone, Copy)]
struct Upright {
    /// Where its own origin is on the ground, and how high.
    origin: [f64; 2],
    base: f64,
    /// The way its own x runs, and the way its thickness grows from the face
    /// its outline is drawn on, each one unit long.
    x: [f64; 2],
    out: [f64; 2],
}

/// The widest and narrowest corners, measured inside, that fingers are cut
/// for: a three-sided box and a twelve-sided one.
pub const SHARPEST: f64 = 60.0;
pub const FLATTEST: f64 = 150.0;

/// A panel whatever its outline: the space it fills, how its own x and y run,
/// and the sides joints can be cut into. It is either squared up with the
/// world's axes, or stands upright turned to them, or both.
struct Part {
    id: PanelId,
    name: String,
    /// The corners of its outline as drawn, counter-clockwise from the lowest,
    /// in its own x and y. A curve is a run of short straight stretches.
    corners: Vec<[f64; 2]>,
    /// For each corner, the edge that runs from it to the next, if that
    /// stretch is a drawn line squared up with the panel's own x and y.
    edges: Vec<Option<Edge>>,
    /// For each corner, the drawn line that runs from it to the next,
    /// whichever way it runs. One that is not squared up can still be notched
    /// where a turned wall stands along it.
    lines: Vec<Option<EntityId>>,
    /// The holes drawn in it, each clockwise.
    holes: Vec<Vec<[f64; 2]>>,
    /// The rectangle its outline fits in.
    extent: Rect,
    thickness: f64,
    /// The room its material gives a press, a snug and a loose joint.
    clearances: [f64; 3],
    lo: [f64; 3],
    hi: [f64; 3],
    /// Whether it is squared up with the world's axes. The next two say how;
    /// for a panel that is not, they mean nothing and must not be read.
    squared: bool,
    /// The world axis its thickness runs along.
    normal: usize,
    /// The world axis, and the direction along it, of its own x and of its own y.
    axes: [(usize, f64); 2],
    origin: [f64; 3],
    /// How it runs seen from above, if it stands upright.
    upright: Option<Upright>,
    /// What its joints cut into each edge.
    features: Vec<Feature>,
    /// The slots its joints cut through its face, in its own x and y.
    slots: Vec<Rect>,
}

impl Part {
    /// The extra room cut into this panel's slots and notches for a joint with this fit.
    fn clearance(&self, fit: Fit) -> f64 {
        self.clearances[fit as usize]
    }

    /// A panel narrower than twice its thickness cannot hold a tab one
    /// thickness deep and have anything left, so it is not jointed.
    fn too_narrow(&self) -> bool {
        self.extent.width().min(self.extent.length()) < 2.0 * self.thickness - TOLERANCE
    }

    /// Whether a tab would stand in, or within a thickness of, a slot already
    /// cut into the same edge.
    fn slotted_near(&self, tab: &Feature) -> bool {
        let margin = self.thickness;
        self.features.iter().any(|f| f.edge == tab.edge && f.out < 0.0 && f.from - margin < tab.to && tab.from < f.to + margin)
    }

    /// Which way an edge faces. Only asked of edges a joint can be cut into.
    fn side(&self, edge: usize) -> Side {
        self.edges[edge].expect("features are only cut into straight edges").side
    }

    /// Where an edge starts and ends: along the axis it runs on, lowest
    /// first, if it is squared up; otherwise as a distance from its first corner.
    fn reach(&self, edge: usize) -> (f64, f64) {
        let (a, b) = (self.corners[edge], self.corners[(edge + 1) % self.corners.len()]);
        match self.edges[edge] {
            Some(squared) => {
                let axis = runs_along(squared.side);
                (a[axis].min(b[axis]), a[axis].max(b[axis]))
            }
            None => (0.0, (b[0] - a[0]).hypot(b[1] - a[1])),
        }
    }

    /// The corners of the outline seen from above, for a panel that lies level.
    fn seen_from_above(&self) -> Vec<[f64; 2]> {
        let (ix, iy) = (self.own_axis(0), self.own_axis(1));
        self.corners.iter().map(|c| [self.world(ix, c[ix]), self.world(iy, c[iy])]).collect()
    }

    /// Where an edge lies on the axis it faces along: the x or y all of it shares.
    fn level(&self, edge: usize) -> f64 {
        self.corners[edge][1 - runs_along(self.side(edge))]
    }

    /// A place on one of the panel's own axes, as a place on the world axis it runs along.
    fn world(&self, own: usize, value: f64) -> f64 {
        self.origin[self.axes[own].0] + self.axes[own].1 * value
    }

    /// Which of the panel's own axes runs along a world axis.
    fn own_axis(&self, world: usize) -> usize {
        if self.axes[0].0 == world { 0 } else { 1 }
    }

    /// The stretches of `from..to` along one world axis where a band of the
    /// panel's face, `low..high` wide on the other, is all material: where
    /// another panel that thick can land on this one. Each stretch comes with
    /// the edge of this panel the band lies flush along, if it does: the high
    /// one if it is flush along both.
    fn lands(&self, along: usize, from: f64, to: f64, across: usize, low: f64, high: f64) -> Vec<(f64, f64, Option<usize>)> {
        let (iu, iv) = (self.own_axis(along), self.own_axis(across));
        let points: Vec<[f64; 2]> = self.corners.iter().map(|c| [self.world(iu, c[iu]), self.world(iv, c[iv])]).collect();
        landings(&points, |i| self.edges[i].is_some(), from, to, low, high)
    }
}

/// The stretches of `from..to` along the first of two axes where a band
/// `low..high` wide on the second lies wholly inside an outline given in those
/// axes. Each comes with the side of the outline the band lies flush along,
/// if it does and a joint can be cut into that side: the high one if both.
fn landings(points: &[[f64; 2]], jointable: impl Fn(usize) -> bool, from: f64, to: f64, low: f64, high: f64) -> Vec<(f64, f64, Option<usize>)> {
    let n = points.len();
    let side = |i: usize| (points[i], points[(i + 1) % n]);
    // Where anything about the outline can change: at its corners, and
    // where it passes through either edge of the band.
    let mut stops = vec![from, to];
    for i in 0..n {
        let (a, b) = side(i);
        stops.push(a[0]);
        for v in [low, high] {
            if (a[1] - v) * (b[1] - v) < 0.0 {
                stops.push(a[0] + (v - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
            }
        }
    }
    stops.retain(|&u| u >= from && u <= to);
    stops.sort_by(f64::total_cmp);
    let mut found: Vec<(f64, f64, Option<usize>)> = Vec::new();
    for pair in stops.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if end - start <= TOLERANCE {
            continue;
        }
        let u = (start + end) / 2.0;
        // The outline's height where each of its sides passes this place.
        let passing = (0..n).filter_map(|i| {
            let (a, b) = side(i);
            ((a[0] > u) != (b[0] > u)).then(|| (i, a[1] + (u - a[0]) / (b[0] - a[0]) * (b[1] - a[1])))
        });
        let (mut below_middle, mut cut_into, mut flush_low, mut flush_high) = (0, false, None, None);
        for (i, v) in passing {
            if v < (low + high) / 2.0 {
                below_middle += 1;
            }
            if v > low + TOLERANCE && v < high - TOLERANCE {
                cut_into = true;
            } else if jointable(i) && (v - low).abs() <= TOLERANCE {
                flush_low = Some(i);
            } else if jointable(i) && (v - high).abs() <= TOLERANCE {
                flush_high = Some(i);
            }
        }
        if below_middle % 2 == 0 || cut_into {
            continue;
        }
        let flush = flush_high.or(flush_low);
        match found.last_mut() {
            Some(last) if last.1 == start && last.2 == flush => last.1 = end,
            _ => found.push((start, end, flush)),
        }
    }
    found
}

/// A tab standing out from one edge of a panel, or a notch cut into it.
#[derive(Debug, Clone, Copy)]
struct Feature {
    /// The edge it is on: the corner the edge starts from.
    edge: usize,
    /// Where it starts and ends along the edge: in the panel's own x or y if
    /// the edge is squared up with them, and otherwise as distances from the
    /// corner the edge starts from.
    from: f64,
    to: f64,
    /// How far it stands out. A notch goes the other way and is negative.
    out: f64,
}

/// Work out every joint in a document and the outlines they leave.
pub fn build(document: &Document) -> Built {
    let mut parts: Vec<Option<Part>> = document.panels.iter().map(|p| part(document, p.id)).collect();
    let mut joints = Vec::new();
    let mut too_narrow: Vec<String> = Vec::new();

    // Panels that cross are slotted first, so that tabs can keep clear of the slots.
    for i in 0..parts.len() {
        for j in i + 1..parts.len() {
            let (Some(a), Some(b)) = (&parts[i], &parts[j]) else { continue };
            let Some(crossing) = cross(a, b) else { continue };
            // The user's choice names the panel slotted from above first;
            // otherwise the earlier panel is, and the later one drops onto it.
            let chosen = document.joint_between(a.id, b.id);
            let (upper, lower) = if chosen.is_some_and(|c| c.a.panel == b.id) { (j, i) } else { (i, j) };
            let (above, below) = (parts[upper].as_ref().expect("checked"), parts[lower].as_ref().expect("checked"));
            let fit = chosen.map_or(Fit::Snug, |c| c.fit);
            let slots = [half_slot(above, below, &crossing, true, fit), half_slot(below, above, &crossing, false, fit)];
            let edge_of = |part: &Part, slot: &Option<Feature>| slot.and_then(|s| part.edges[s.edge]).map(|e| e.id);
            let mut view = JointView {
                panels: [above.id, below.id],
                names: [above.name.clone(), below.name.clone()],
                edges: [edge_of(above, &slots[0]), edge_of(below, &slots[1])],
                meeting: Meeting::Cross,
                kind: Made::Butt,
                chosen: chosen.is_some(),
                line: crossing.line,
                length: crossing.to - crossing.from,
                angle: 90.0,
                finger_count: 0,
                finger_width: 0.0,
                asked_width: None,
                asked_count: None,
                fit,
                problem: None,
            };
            match slots {
                [Some(from_above), Some(from_below)] if crossing.whole => {
                    if clashes(above, &[from_above]) || clashes(below, &[from_below]) {
                        view.problem = Some("Another joint already uses part of that edge".into());
                    } else {
                        view.kind = Made::HalfLap;
                        parts[upper].as_mut().expect("checked").features.push(from_above);
                        parts[lower].as_mut().expect("checked").features.push(from_below);
                    }
                }
                _ => view.problem = Some("One of them does not have a straight edge to slot where they cross".into()),
            }
            joints.push(view);
        }
    }

    for i in 0..parts.len() {
        for j in i + 1..parts.len() {
            let (Some(a), Some(b)) = (&parts[i], &parts[j]) else { continue };
            // Whichever of the two ends against the other, everywhere it does.
            let either = |p: &Part, q: &Part| meet(p, q).into_iter().chain(stands(p, q)).collect::<Vec<Met>>();
            let (p, q, meetings) = match either(a, b) {
                found if !found.is_empty() => (i, j, found),
                _ => (j, i, either(b, a)),
            };
            for met in meetings {
                let (ending, carrying) = (parts[p].as_ref().expect("checked"), parts[q].as_ref().expect("checked"));
                let chosen = document.joint_between(ending.id, carrying.id);
                let wanted = chosen.map_or(JointKind::Finger, |j| j.kind);
                let mut view = JointView {
                    panels: [ending.id, carrying.id],
                    names: [ending.name.clone(), carrying.name.clone()],
                    edges: [ending.lines[met.ending], met.carrying.and_then(|c| carrying.lines[c])],
                    meeting: met.meeting,
                    kind: Made::Butt,
                    chosen: chosen.is_some(),
                    line: met.line,
                    length: met.to - met.from,
                    angle: 90.0,
                    finger_count: 0,
                    finger_width: 0.0,
                    asked_width: chosen.and_then(|j| j.finger_width),
                    asked_count: chosen.and_then(|j| j.finger_count),
                    fit: chosen.map_or(Fit::Snug, |j| j.fit),
                    problem: None,
                };
                if wanted == JointKind::Finger {
                    let thickest = ending.thickness.max(carrying.thickness);
                    let count = match [ending, carrying].into_iter().find(|s| s.too_narrow()) {
                        _ if met.footing.is_some() && met.carrying.is_none() => Err(format!("{} is turned on {}, so it can be jointed only along an edge of it", ending.name, carrying.name)),
                        Some(narrow) => {
                            if !too_narrow.contains(&narrow.name) {
                                too_narrow.push(narrow.name.clone());
                            }
                            Err(format!("{} is too narrow to joint: {NARROW_RULE}", narrow.name))
                        }
                        None => fingers(view.length, thickest, view.asked_width, view.asked_count),
                    };
                    match count {
                        Ok(count) => {
                            let (mut tabs, mut notches, mut slots) = cut(ending, carrying, &met, count, view.fit);
                            // A tab that would stand where a half-lap slot opens is left out,
                            // along with whatever was to receive it.
                            let in_a_slot: Vec<bool> = tabs.iter().map(|tab| ending.slotted_near(tab)).collect();
                            let mut keep = in_a_slot.iter().map(|gone| !gone);
                            tabs.retain(|_| keep.next().unwrap_or(true));
                            let mut keep = in_a_slot.iter().map(|gone| !gone);
                            notches.retain(|_| keep.next().unwrap_or(true));
                            let mut keep = in_a_slot.iter().map(|gone| !gone);
                            slots.retain(|_| keep.next().unwrap_or(true));
                            if tabs.is_empty() {
                                view.problem = Some("Half-lap slots leave no room for tabs along this edge".into());
                            } else if clashes(ending, &tabs) || clashes(carrying, &notches) {
                                view.problem = Some("Another joint already uses part of this edge".into());
                            } else if slots.iter().any(|slot| too_near_an_edge(carrying, slot)) {
                                view.problem = Some(format!("It is too close to the edge of {} to cut slots", carrying.name));
                            } else if slots.iter().any(|slot| carrying.slots.iter().any(|old| overlap(slot, old))) {
                                view.problem = Some(format!("Another joint already has slots there in {}", carrying.name));
                            } else {
                                view.kind = if met.meeting == Meeting::Corner { Made::Finger } else { Made::TabSlot };
                                view.finger_count = count;
                                view.finger_width = view.length / f64::from(count);
                                parts[p].as_mut().expect("checked").features.extend(tabs);
                                let carrying = parts[q].as_mut().expect("checked");
                                carrying.features.extend(notches);
                                carrying.slots.extend(slots);
                            }
                        }
                        Err(problem) => view.problem = Some(problem),
                    }
                }
                joints.push(view);
            }
        }
    }

    // Upright panels turned to each other meet end to end at a corner, and
    // share it: each has fingers the other has gaps for.
    for i in 0..parts.len() {
        for j in i + 1..parts.len() {
            let (Some(a), Some(b)) = (&parts[i], &parts[j]) else { continue };
            for turn in turns(a, b) {
                let (a, b) = (parts[i].as_ref().expect("checked"), parts[j].as_ref().expect("checked"));
                // The first panel named has the fingers that stop short of both
                // ends. The user's choice says which. Otherwise it is the one
                // that meets the corner at the far end of its own x, so that
                // walls set out one after another round a floor all come out
                // alike; and if both do or neither does, the earlier one.
                let chosen = document.joint_between(a.id, b.id);
                let at_its_far_end = |part: &Part, end: usize| part.edges[end].is_some_and(|e| e.side == Side::MaxX);
                let swapped = match chosen {
                    Some(choice) => choice.a.panel == b.id,
                    None => at_its_far_end(b, turn.ends[1]) && !at_its_far_end(a, turn.ends[0]),
                };
                let (first, second, f, g) = if swapped { (b, a, 1, 0) } else { (a, b, 0, 1) };
                let wanted = chosen.map_or(JointKind::Finger, |j| j.kind);
                let mut view = JointView {
                    panels: [first.id, second.id],
                    names: [first.name.clone(), second.name.clone()],
                    edges: [first.edges[turn.ends[f]].map(|e| e.id), second.edges[turn.ends[g]].map(|e| e.id)],
                    meeting: Meeting::Corner,
                    kind: Made::Butt,
                    chosen: chosen.is_some(),
                    line: turn.line,
                    length: turn.to - turn.from,
                    angle: turn.angle,
                    finger_count: 0,
                    finger_width: 0.0,
                    asked_width: chosen.and_then(|j| j.finger_width),
                    asked_count: chosen.and_then(|j| j.finger_count),
                    fit: chosen.map_or(Fit::Snug, |j| j.fit),
                    problem: None,
                };
                if wanted == JointKind::Finger {
                    let count = match (&turn.reach, [a, b].into_iter().find(|s| s.too_narrow())) {
                        (Err(problem), _) => Err(problem.clone()),
                        (_, Some(narrow)) => {
                            if !too_narrow.contains(&narrow.name) {
                                too_narrow.push(narrow.name.clone());
                            }
                            Err(format!("{} is too narrow to joint: {NARROW_RULE}", narrow.name))
                        }
                        (Ok(_), None) => fingers(view.length, a.thickness.max(b.thickness), view.asked_width, view.asked_count),
                    };
                    match (count, &turn.reach) {
                        (Ok(count), Ok(reach)) => {
                            let on_first = fingers_at_a_turn(first, turn.ends[f], &turn, count, true, reach[f], view.fit);
                            let on_second = fingers_at_a_turn(second, turn.ends[g], &turn, count, false, reach[g], view.fit);
                            if overlaps(first, &on_first) || overlaps(second, &on_second) {
                                view.problem = Some("Another joint already uses part of this edge".into());
                            } else {
                                view.kind = Made::Finger;
                                view.finger_count = count;
                                view.finger_width = view.length / f64::from(count);
                                parts[if swapped { j } else { i }].as_mut().expect("checked").features.extend(on_first);
                                parts[if swapped { i } else { j }].as_mut().expect("checked").features.extend(on_second);
                            }
                        }
                        (Err(problem), _) => view.problem = Some(problem),
                        (Ok(_), Err(problem)) => view.problem = Some(problem.clone()),
                    }
                }
                joints.push(view);
            }
        }
    }

    let outlines = document
        .panels
        .iter()
        .zip(&parts)
        .map(|(panel, part)| {
            let built = match part {
                Some(part) => {
                    // A hole runs clockwise.
                    let hole = |r: &Rect| vec![r.min, [r.min[0], r.max[1]], r.max, [r.max[0], r.min[1]]];
                    Ok(Outline { outer: shaped(part), holes: part.holes.iter().cloned().chain(part.slots.iter().map(hole)).collect() })
                }
                // A panel that is tilted, or whose outline does not close, is left as drawn.
                None => match document.sketch(panel.sketch) {
                    Some(sketch) => outline(sketch).map_err(|e| e.to_string()),
                    None => Err("its outline is missing".to_owned()),
                },
            };
            (panel.id, built)
        })
        .collect();
    Built { outlines, joints, too_narrow }
}

/// How many fingers a joint `length` long gets, counting both panels'. An
/// asked-for count is used as given; otherwise the count that brings each
/// finger nearest the asked-for width, or three thicknesses.
pub fn fingers(length: f64, thickness: f64, width: Option<f64>, count: Option<u32>) -> Result<u32, String> {
    let fewest = f64::from(FEWEST_FINGERS);
    if length < fewest * thickness - TOLERANCE {
        return Err("This edge is too short for fingers as wide as the material is thick".into());
    }
    if let Some(count) = count {
        if length / f64::from(count) < thickness - TOLERANCE {
            return Err("That many fingers would each be narrower than the material is thick".into());
        }
        return Ok(count);
    }
    let aim = width.unwrap_or(FINGER_WIDTH_IN_THICKNESSES * thickness).max(thickness);
    // The odd counts either side of the ideal; take the one whose fingers are nearer the aim.
    let ideal = (length / aim).max(fewest);
    let below = ((ideal.floor() as u32).saturating_sub(1) | 1).max(FEWEST_FINGERS);
    let above = below + 2;
    let off = |n: u32| (length / f64::from(n) - aim).abs();
    let mut count = if off(above) < off(below) { above } else { below };
    while count > FEWEST_FINGERS && length / f64::from(count) < thickness - TOLERANCE {
        count -= 2;
    }
    Ok(count)
}

/// One meeting, seen from the panel that ends against the other.
struct Met {
    meeting: Meeting,
    /// The world axis the joint runs along, and where it starts and ends on it.
    along: usize,
    from: f64,
    to: f64,
    /// The edge of the ending panel that touches the other panel's face.
    ending: usize,
    /// At a corner, the edge of the carrying panel the ending panel is flush with.
    carrying: Option<usize>,
    line: [[f64; 3]; 2],
    /// For a wall turned on the floor it stands on: `from` and `to` are places
    /// along the wall's own x, and this turns such a place into a distance
    /// along the floor's edge, as the distance at the wall's origin and
    /// whether the two run the same way (1) or opposite ways (-1).
    footing: Option<(f64, f64)>,
}

/// Where two panels cross: each carries on through the other.
struct Crossing {
    /// The world axis the crossing runs along, and where it starts and ends on it.
    along: usize,
    from: f64,
    to: f64,
    line: [[f64; 3]; 2],
    /// Whether both panels are solid all the way along it.
    whole: bool,
}

/// Whether two panels pass right through each other, and where.
fn cross(p: &Part, q: &Part) -> Option<Crossing> {
    if !p.squared || !q.squared || p.normal == q.normal {
        return None;
    }
    let (kp, kq) = (p.normal, q.normal);
    let along = 3 - kp - kq;
    // Each one's thickness lies inside the other, clear of its ends.
    let inside = |k: usize, thin: &Part, wide: &Part| thin.lo[k] > wide.lo[k] + TOLERANCE && thin.hi[k] < wide.hi[k] - TOLERANCE;
    if !inside(kp, p, q) || !inside(kq, q, p) {
        return None;
    }
    let (from, to) = (p.lo[along].max(q.lo[along]), p.hi[along].min(q.hi[along]));
    if to - from <= TOLERANCE {
        return None;
    }
    // Where each is solid under the other's thickness. A panel cut away there
    // altogether is not crossed at all.
    let solid = [p.lands(along, from, to, kq, q.lo[kq], q.hi[kq]), q.lands(along, from, to, kp, p.lo[kp], p.hi[kp])];
    if solid.iter().any(Vec::is_empty) {
        return None;
    }
    let whole = solid.iter().all(|runs| runs.len() == 1 && runs[0].0 - from <= TOLERANCE && to - runs[0].1 <= TOLERANCE);
    let mut start = [0.0; 3];
    start[kp] = (p.lo[kp] + p.hi[kp]) / 2.0;
    start[kq] = (q.lo[kq] + q.hi[kq]) / 2.0;
    let mut end = start;
    start[along] = from;
    end[along] = to;
    Some(Crossing { along, from, to, line: [start, end], whole })
}

/// The slot a half-lap cuts into `panel` to let `other` through: from the
/// panel's high edge down to the middle of the crossing, or from its low edge
/// up to it. It is as wide as the other panel is thick, plus the clearance.
/// `None` if the panel has no straight edge there to cut it into.
fn half_slot(panel: &Part, other: &Part, crossing: &Crossing, from_above: bool, fit: Fit) -> Option<Feature> {
    let middle = (crossing.from + crossing.to) / 2.0;
    let ease = panel.clearance(fit) / 2.0;
    let k = other.normal;
    let (from, to) = own_range(panel, k, other.lo[k] - ease, other.hi[k] + ease);
    // The edge facing that way that the slot opens in: the outermost one that spans it.
    let side = side_facing(panel, crossing.along, from_above);
    let own = 1 - runs_along(side);
    let height = |edge: usize| panel.world(own, panel.level(edge));
    let spans = |edge: &usize| panel.reach(*edge).0 <= from && panel.reach(*edge).1 >= to;
    let facing = (0..panel.edges.len()).filter(|&i| panel.edges[i].is_some_and(|e| e.side == side)).filter(spans);
    let edge = if from_above { facing.max_by(|&a, &b| height(a).total_cmp(&height(b))) } else { facing.min_by(|&a, &b| height(a).total_cmp(&height(b))) }?;
    let depth = if from_above { height(edge) - middle } else { middle - height(edge) };
    (depth > TOLERANCE).then_some(Feature { edge, from, to, out: -depth })
}

/// Everywhere one of `p`'s edges ends against `q`'s face.
fn meet(p: &Part, q: &Part) -> Vec<Met> {
    let mut found = Vec::new();
    if !p.squared || !q.squared || p.normal == q.normal {
        return found;
    }
    let (kp, kq) = (p.normal, q.normal);
    let along = 3 - kp - kq;
    let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
    // p stops at one of q's faces: its upper one from above, or its lower one from below.
    for below in [false, true] {
        let side = side_facing(p, kq, below);
        let face = if below { q.lo[kq] } else { q.hi[kq] };
        let own = runs_along(side);
        for ending in 0..p.edges.len() {
            if !p.edges[ending].is_some_and(|e| e.side == side) || !near(p.world(1 - own, p.level(ending)), face) {
                continue;
            }
            let (low, high) = p.reach(ending);
            let (a, b) = (p.world(own, low), p.world(own, high));
            let (from, to) = (a.min(b).max(q.lo[along]), a.max(b).min(q.hi[along]));
            if to - from <= TOLERANCE {
                continue;
            }
            // All of p's thickness lands on q. Where an edge lands partly along
            // q's edge and partly inside it, as a wall does at an inside corner
            // of its floor, a leftover no longer than p is thick is not a joint.
            let landings = q.lands(along, from, to, kp, p.lo[kp], p.hi[kp]);
            let several = landings.len() > 1;
            for (from, to, carrying) in landings {
                if several && to - from <= p.thickness + TOLERANCE {
                    continue;
                }
                let meeting = if carrying.is_some() { Meeting::Corner } else { Meeting::Tee };
                let mut start = [0.0; 3];
                start[kq] = (q.lo[kq] + q.hi[kq]) / 2.0;
                start[kp] = (p.lo[kp] + p.hi[kp]) / 2.0;
                let mut end = start;
                start[along] = from;
                end[along] = to;
                found.push(Met { meeting, along, from, to, ending, carrying, line: [start, end], footing: None });
            }
        }
    }
    found
}

/// Everywhere the foot of an upright panel turned to the world's axes stands
/// on a panel that lies level, or its head ends under one. A squared-up
/// panel standing on another is found by [`meet`].
fn stands(p: &Part, q: &Part) -> Vec<Met> {
    let mut found = Vec::new();
    let Some(up) = p.upright else { return found };
    if p.squared || !q.squared || q.normal != 2 {
        return found;
    }
    // The level panel's outline in the wall's own terms: along its x, and
    // across its thickness from the face its outline is drawn on.
    let floor = q.seen_from_above();
    let seen: Vec<[f64; 2]> = floor.iter().map(|w| {
        let d = [w[0] - up.origin[0], w[1] - up.origin[1]];
        [d[0] * up.x[0] + d[1] * up.x[1], d[0] * up.out[0] + d[1] * up.out[1]]
    }).collect();
    for (side, face) in [(Side::MinY, q.hi[2]), (Side::MaxY, q.lo[2])] {
        for ending in 0..p.edges.len() {
            if !p.edges[ending].is_some_and(|e| e.side == side) || (up.base + p.level(ending) - face).abs() > TOLERANCE {
                continue;
            }
            let (low, high) = p.reach(ending);
            let landings = landings(&seen, |i| q.lines[i].is_some(), low, high, 0.0, p.thickness);
            let several = landings.len() > 1;
            for (from, to, carrying) in landings {
                if several && to - from <= p.thickness + TOLERANCE {
                    continue;
                }
                // How far along the floor's edge the wall's origin is, and which way the wall runs along it.
                let footing = match carrying {
                    Some(edge) => {
                        let (a, b) = (floor[edge], floor[(edge + 1) % floor.len()]);
                        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
                        let along = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
                        let start = (up.origin[0] - a[0]) * along[0] + (up.origin[1] - a[1]) * along[1];
                        (start, (up.x[0] * along[0] + up.x[1] * along[1]).signum())
                    }
                    None => (0.0, 1.0),
                };
                let middle = |u: f64| [up.origin[0] + up.x[0] * u + up.out[0] * p.thickness / 2.0, up.origin[1] + up.x[1] * u + up.out[1] * p.thickness / 2.0, (q.lo[2] + q.hi[2]) / 2.0];
                let meeting = if carrying.is_some() { Meeting::Corner } else { Meeting::Tee };
                found.push(Met { meeting, along: 2, from, to, ending, carrying, line: [middle(from), middle(to)], footing: Some(footing) });
            }
        }
    }
    found
}

/// A corner where two upright panels turned to each other meet end to end:
/// the inside faces of both end on one upright line.
struct Turn {
    /// The end edge of each panel.
    ends: [usize; 2],
    /// How high the joint starts and ends.
    from: f64,
    to: f64,
    /// The angle between the panels inside the corner, in degrees.
    angle: f64,
    /// For each panel, how far its fingers reach past the inside corner and
    /// how far it is cut back between them, measured along the panel. Or why
    /// fingers cannot be cut here.
    reach: Result<[(f64, f64); 2], String>,
    /// The inside corner, from the bottom of the joint to its top.
    line: [[f64; 3]; 2],
}

/// How far the fingers of two panels reach at a corner of `angle` degrees,
/// and how far each panel is cut back between its fingers: both measured
/// along the panel from where its inside face ends at the inside corner, for
/// panels `t[0]` and `t[1]` thick. Parts come off a laser with square edges,
/// so a corner that is not square cannot close completely. The rule is that
/// nothing ever stands proud of the outside of the box:
///
/// - At a square corner or a wider one, each finger runs until its outer face
///   reaches the outside corner, and the other panel is cut back just far
///   enough to let it past. At 90 degrees that is a finger one thickness long
///   and no cutting back: an ordinary finger joint.
/// - At a sharper corner, each finger runs until its inside edge reaches the
///   other panel's outer face. Running on to the outside corner would leave
///   points standing out past the other panel.
pub fn reach_at(angle: f64, t: [f64; 2]) -> Result<[(f64, f64); 2], String> {
    if !(SHARPEST - 1e-6..=FLATTEST + 1e-6).contains(&angle) {
        return Err(format!("They meet at {} degrees. Fingers are cut for corners from {SHARPEST} to {FLATTEST} degrees", (angle * 10.0).round() / 10.0));
    }
    let (sin, cos) = angle.to_radians().sin_cos();
    // Within a millionth of square is square, so that a square corner between
    // turned panels comes out exactly as one between squared-up panels does.
    let cos = if cos.abs() <= TOLERANCE { 0.0 } else { cos };
    let sin = if cos == 0.0 { 1.0 } else { sin };
    let tip = |own: f64, other: f64| if cos <= 0.0 { (other + own * cos) / sin } else { other / sin };
    let tips = [tip(t[0], t[1]), tip(t[1], t[0])];
    // With panels of one thickness the shortest finger, at the flattest corner,
    // is a little over a quarter of the thickness. A thicker panel shortens
    // the thinner one's fingers further, down to nothing.
    if tips.iter().any(|&tip| tip < 0.25 * t[0].min(t[1])) {
        return Err("Their thicknesses are too different for fingers at this angle".into());
    }
    // A panel is cut back to clear the inside edge of the other's finger.
    let back = |others_tip: f64| (others_tip * cos).min(0.0);
    Ok([(tips[0], back(tips[1])), (tips[1], back(tips[0]))])
}

/// Every corner at which two upright panels meet end to end. Squared-up walls
/// drawn the usual way, one running past the end of the other, do not: there
/// the inside face of one ends on the outside face of the other.
fn turns(p: &Part, q: &Part) -> Vec<Turn> {
    let mut found = Vec::new();
    let (Some(up), Some(uq)) = (p.upright, q.upright) else { return found };
    /// An end edge of an upright panel: where it is seen from above on each
    /// of the panel's faces, the face its outline is drawn on first; the way
    /// the panel runs back from it; and how high it starts and ends.
    struct End {
        edge: usize,
        faces: [[f64; 2]; 2],
        back: [f64; 2],
        low: f64,
        high: f64,
    }
    let ends = |part: &Part, u: Upright| -> Vec<End> {
        (0..part.edges.len())
            .filter_map(|i| {
                let side = part.edges[i]?.side;
                let back = match side {
                    Side::MaxX => [-u.x[0], -u.x[1]],
                    Side::MinX => u.x,
                    Side::MinY | Side::MaxY => return None,
                };
                let level = part.level(i);
                let drawn = [u.origin[0] + u.x[0] * level, u.origin[1] + u.x[1] * level];
                let far = [drawn[0] + u.out[0] * part.thickness, drawn[1] + u.out[1] * part.thickness];
                let (low, high) = part.reach(i);
                Some(End { edge: i, faces: [drawn, far], back, low: u.base + low, high: u.base + high })
            })
            .collect()
    };
    let dot = |a: [f64; 2], b: [f64; 2]| a[0] * b[0] + a[1] * b[1];
    let ends_of_q = ends(q, uq);
    for End { edge: ep, faces: faces_p, back: back_p, low: low_p, high: high_p } in ends(p, up) {
        for &End { edge: eq, faces: faces_q, back: back_q, low: low_q, high: high_q } in &ends_of_q {
            let (from, to) = (low_p.max(low_q), high_p.min(high_q));
            if to - from <= TOLERANCE {
                continue;
            }
            // Which face of each ends on the line they share, if any do.
            let shared = (0..2).flat_map(|a| (0..2).map(move |b| (a, b))).find(|&(a, b)| (faces_p[a][0] - faces_q[b][0]).hypot(faces_p[a][1] - faces_q[b][1]) <= TOLERANCE);
            let Some((a, b)) = shared else { continue };
            // It is the inside corner if each panel's thickness lies away from the other panel.
            let across = |faces: [[f64; 2]; 2], near: usize| [faces[1 - near][0] - faces[near][0], faces[1 - near][1] - faces[near][1]];
            if dot(across(faces_p, a), back_q) >= -TOLERANCE || dot(across(faces_q, b), back_p) >= -TOLERANCE {
                continue;
            }
            let angle = dot(back_p, back_q).clamp(-1.0, 1.0).acos().to_degrees();
            let corner = faces_p[a];
            found.push(Turn {
                ends: [ep, eq],
                from,
                to,
                angle,
                reach: reach_at(angle, [p.thickness, q.thickness]),
                line: [[corner[0], corner[1], from], [corner[0], corner[1], to]],
            });
        }
    }
    found
}

/// What a corner between turned panels cuts into one of them: a finger in
/// every second place up the joint, reaching `reach.0` past the inside
/// corner, and the edge cut back by `reach.1` in the places between. The
/// panel with `inner` fingers has them in the places that miss both ends.
/// Each finger is narrower, and each gap wider, by half the panel's
/// clearance, so that two panels of one material go together with the same
/// room as at a square corner.
fn fingers_at_a_turn(part: &Part, edge: usize, turn: &Turn, count: u32, inner: bool, reach: (f64, f64), fit: Fit) -> Vec<Feature> {
    let base = part.upright.expect("only upright panels turn a corner").base;
    let (from, to) = (turn.from - base, turn.to - base);
    let width = (to - from) / f64::from(count);
    let ease = part.clearance(fit) / 4.0;
    let fingered = |place: u32| (place % 2 == 1) == inner;
    // Where each place starts: the line between two places moves toward the finger.
    let starts: Vec<f64> = (0..=count)
        .map(|k| match k {
            0 => from,
            k if k == count => to,
            k => from + width * f64::from(k) + if fingered(k) { ease } else { -ease },
        })
        .collect();
    (0..count)
        .filter_map(|k| {
            let out = if fingered(k) { reach.0 } else { reach.1 };
            (out.abs() > TOLERANCE).then_some(Feature { edge, from: starts[k as usize], to: starts[k as usize + 1], out })
        })
        .collect()
}

/// Whether any of these features would overlap one already on the panel.
fn overlaps(part: &Part, new: &[Feature]) -> bool {
    new.iter().any(|f| part.features.iter().any(|old| old.edge == f.edge && old.from < f.to - TOLERANCE && f.from < old.to - TOLERANCE))
}

/// The side of a panel that faces along a world axis, toward its high end or its low end.
fn side_facing(part: &Part, axis: usize, high: bool) -> Side {
    let own = part.own_axis(axis);
    let toward_max = high == (part.axes[own].1 > 0.0);
    match (own, toward_max) {
        (0, true) => Side::MaxX,
        (0, false) => Side::MinX,
        (_, true) => Side::MaxY,
        (_, false) => Side::MinY,
    }
}

/// A stretch of a world axis, in a panel's own x or y, lowest first.
fn own_range(part: &Part, axis: usize, from: f64, to: f64) -> (f64, f64) {
    let (_, direction) = part.axes.iter().find(|(a, _)| *a == axis).expect("the joint runs along one of the panel's axes");
    let own = |world: f64| direction * (world - part.origin[axis]);
    let (a, b) = (own(from), own(to));
    (a.min(b), a.max(b))
}

/// What a joint cuts: the tabs it adds to the ending panel, and what it takes
/// from the carrying one to receive them. At a corner that is notches in the
/// carrying panel's edge; at a tee it is slots through its face. Tabs are
/// counted along the joint from one end and the ending panel has every second
/// one, so the carrying panel keeps both ends.
fn cut(ending: &Part, carrying: &Part, met: &Met, count: u32, fit: Fit) -> (Vec<Feature>, Vec<Feature>, Vec<Rect>) {
    let width = (met.to - met.from) / f64::from(count);
    let ease = carrying.clearance(fit) / 2.0;
    let mut tabs = Vec::new();
    let mut notches = Vec::new();
    let mut slots = Vec::new();
    for i in (1..count).step_by(2) {
        let (from, to) = (met.from + width * f64::from(i), met.from + width * f64::from(i + 1));
        if let Some((start, way)) = met.footing {
            // Along the turned wall's foot the places are already in its own x.
            tabs.push(Feature { edge: met.ending, from, to, out: carrying.thickness });
            if let Some(edge) = met.carrying {
                let (a, b) = (start + way * (from - ease), start + way * (to + ease));
                notches.push(Feature { edge, from: a.min(b), to: a.max(b), out: -ending.thickness });
            }
            continue;
        }
        let (a, b) = own_range(ending, met.along, from, to);
        tabs.push(Feature { edge: met.ending, from: a, to: b, out: carrying.thickness });
        // What receives the tab is wider than it by the carrying panel's clearance.
        let (a, b) = own_range(carrying, met.along, from - ease, to + ease);
        match met.carrying {
            // A notch as deep as the ending panel is thick.
            Some(edge) => notches.push(Feature { edge, from: a, to: b, out: -ending.thickness }),
            // A slot as wide as the ending panel is thick, with the same clearance.
            None => {
                let across = ending.normal;
                let (c, d) = own_range(carrying, across, ending.lo[across] - ease, ending.hi[across] + ease);
                let along_is_x = carrying.axes[0].0 == met.along;
                slots.push(if along_is_x { Rect { min: [a, c], max: [b, d] } } else { Rect { min: [c, a], max: [d, b] } });
            }
        }
    }
    (tabs, notches, slots)
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    (0..2).all(|k| a.min[k] < b.max[k] + TOLERANCE && b.min[k] < a.max[k] + TOLERANCE)
}

/// Whether a slot would leave less than one thickness of material between
/// itself and the panel's edge, or a hole drawn in the panel.
fn too_near_an_edge(part: &Part, slot: &Rect) -> bool {
    let margin = part.thickness - TOLERANCE;
    let middle = [(slot.min[0] + slot.max[0]) / 2.0, (slot.min[1] + slot.max[1]) / 2.0];
    if !within(&part.corners, middle) {
        return true;
    }
    std::iter::once(&part.corners).chain(&part.holes).any(|ring| (0..ring.len()).any(|i| gap(slot, ring[i], ring[(i + 1) % ring.len()]) < margin))
}

/// Whether a point is inside a closed run of corners.
fn within(ring: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut inside = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            inside = !inside;
        }
    }
    inside
}

/// How far a straight stretch from `a` to `b` is from a rectangle: zero if it touches or enters it.
fn gap(rect: &Rect, a: [f64; 2], b: [f64; 2]) -> f64 {
    let inside = |p: [f64; 2]| (0..2).all(|k| p[k] >= rect.min[k] && p[k] <= rect.max[k]);
    if inside(a) || inside(b) {
        return 0.0;
    }
    let corners = [rect.min, [rect.max[0], rect.min[1]], rect.max, [rect.min[0], rect.max[1]]];
    (0..4).map(|i| between(a, b, corners[i], corners[(i + 1) % 4])).fold(f64::INFINITY, f64::min)
}

/// The shortest distance between two straight stretches: zero if they cross.
fn between(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> f64 {
    let turn = |o: [f64; 2], p: [f64; 2], q: [f64; 2]| (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0]);
    if turn(a, b, c) * turn(a, b, d) < 0.0 && turn(c, d, a) * turn(c, d, b) < 0.0 {
        return 0.0;
    }
    let reach = |p: [f64; 2], s: [f64; 2], e: [f64; 2]| {
        let (along, to) = ([e[0] - s[0], e[1] - s[1]], [p[0] - s[0], p[1] - s[1]]);
        let length = along[0] * along[0] + along[1] * along[1];
        let t = if length > 0.0 { ((to[0] * along[0] + to[1] * along[1]) / length).clamp(0.0, 1.0) } else { 0.0 };
        (to[0] - t * along[0]).hypot(to[1] - t * along[1])
    };
    reach(a, c, d).min(reach(b, c, d)).min(reach(c, a, b)).min(reach(d, a, b))
}

/// Whether any of these features would overlap one already on the panel, or
/// run off the end of its edge.
fn clashes(part: &Part, new: &[Feature]) -> bool {
    new.iter().any(|f| {
        let (low, high) = part.reach(f.edge);
        f.from <= low + TOLERANCE
            || f.to >= high - TOLERANCE
            || part.features.iter().any(|old| old.edge == f.edge && old.from < f.to + TOLERANCE && f.from < old.to + TOLERANCE)
    })
}

/// Turns where an edge lies, a place along it and a distance out from it into a point.
type OnEdge = fn(f64, f64, f64) -> [f64; 2];

/// A panel's outline, counter-clockwise from its lowest corner, with tabs and
/// notches along its edges.
fn shaped(part: &Part) -> Vec<[f64; 2]> {
    let mut points = Vec::with_capacity(part.corners.len() + 4 * part.features.len());
    for (index, corner) in part.corners.iter().enumerate() {
        points.push(*corner);
        let Some(edge) = part.edges[index] else {
            // An edge that is not squared up: its features are placed by how
            // far along it they are, and stand out to the right of the way round.
            let next = part.corners[(index + 1) % part.corners.len()];
            let length = (next[0] - corner[0]).hypot(next[1] - corner[1]);
            let along = [(next[0] - corner[0]) / length, (next[1] - corner[1]) / length];
            let at = |s: f64, out: f64| [corner[0] + along[0] * s + along[1] * out, corner[1] + along[1] * s - along[0] * out];
            let mut on_edge: Vec<&Feature> = part.features.iter().filter(|f| f.edge == index).collect();
            on_edge.sort_by(|a, b| a.from.total_cmp(&b.from));
            for f in on_edge {
                points.extend([at(f.from, 0.0), at(f.from, f.out), at(f.to, f.out), at(f.to, 0.0)]);
            }
            continue;
        };
        let level = part.level(index);
        // How a place along the edge and a distance out from it become a
        // point, and whether going round the outline goes up the edge's axis.
        let (at, rising): (OnEdge, bool) = match edge.side {
            Side::MinY => (|level, s, out| [s, level - out], true),
            Side::MaxX => (|level, s, out| [level + out, s], true),
            Side::MaxY => (|level, s, out| [s, level + out], false),
            Side::MinX => (|level, s, out| [level - out, s], false),
        };
        let mut on_edge: Vec<&Feature> = part.features.iter().filter(|f| f.edge == index).collect();
        on_edge.sort_by(|a, b| a.from.total_cmp(&b.from));
        if !rising {
            on_edge.reverse();
        }
        for f in on_edge {
            let (first, last) = if rising { (f.from, f.to) } else { (f.to, f.from) };
            points.extend([at(level, first, 0.0), at(level, first, f.out), at(level, last, f.out), at(level, last, 0.0)]);
        }
    }
    tidy(points)
}

/// Take out of a closed outline any point that repeats the one before it,
/// and any point where the outline doubles straight back on itself. Features
/// that touch each other, or reach a corner, leave both: a corner cut back by
/// a joint would otherwise stay behind as a spike with no width.
fn tidy(mut points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    const SAME: f64 = 1e-9;
    let mut i = 0;
    // Each pass round with nothing to remove counts down to the end.
    let mut clean = 0;
    while points.len() > 3 && clean < points.len() {
        let n = points.len();
        let (a, b, c) = (points[(i + n - 1) % n], points[i % n], points[(i + 1) % n]);
        let (ab, bc) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        let (before, after) = (ab[0].hypot(ab[1]), bc[0].hypot(bc[1]));
        let repeats = after <= SAME;
        let doubles_back = !repeats && before > SAME && (ab[0] * bc[1] - ab[1] * bc[0]).abs() <= SAME * before * after && ab[0] * bc[0] + ab[1] * bc[1] < 0.0;
        if repeats || doubles_back {
            points.remove(i % n);
            i = (i % n + n - 1) % n.max(1);
            clean = 0;
        } else {
            i = (i + 1) % n;
            clean += 1;
        }
    }
    points
}

/// A panel as a part, if it is a rectangle squared up with the world's axes.
fn slab(document: &Document, id: PanelId) -> Option<Part> {
    rect_of(document.sketch(document.panel(id)?.sketch)?)?;
    part(document, id).filter(|part| part.squared)
}

/// A panel as a part, if its outline closes and it is squared up with the world's axes.
fn part(document: &Document, id: PanelId) -> Option<Part> {
    let panel = document.panel(id)?;
    let sketch = document.sketch(panel.sketch)?;
    let material = document.material(panel.material)?;
    let plane = sketch.plane;
    let axis_of = |v: [f64; 3]| {
        let k = (0..3).find(|&k| (v[k].abs() - 1.0).abs() <= TOLERANCE)?;
        (0..3).all(|i| i == k || v[i].abs() <= TOLERANCE).then_some((k, v[k].signum()))
    };
    let squared = match (axis_of(plane.x_axis), axis_of(plane.y_axis), axis_of(plane.normal())) {
        (Some(x), Some(y), Some(n)) => Some((x, y, n)),
        _ => None,
    };
    let depth = match panel.thickness_side {
        ThicknessSide::Positive => material.thickness,
        ThicknessSide::Negative => -material.thickness,
    };
    // Upright: its own y is straight up, so its own x and its thickness lie flat.
    let flat = |v: [f64; 3]| v[2].abs() <= TOLERANCE;
    let normal = plane.normal();
    let upright = (flat(plane.x_axis) && flat(normal) && (plane.y_axis[2] - 1.0).abs() <= TOLERANCE).then(|| Upright {
        origin: [plane.origin[0], plane.origin[1]],
        base: plane.origin[2],
        x: [plane.x_axis[0], plane.x_axis[1]],
        out: [normal[0] * depth.signum(), normal[1] * depth.signum()],
    });
    if squared.is_none() && upright.is_none() {
        return None;
    }
    let traced = traced(sketch).ok()?;
    // Start from the lowest corner, and the leftmost of those, so that the
    // same outline always comes out the same way round from the same place.
    let count = traced.outer.len();
    let first = (0..count).min_by(|&a, &b| {
        let (a, b) = (traced.outer[a].at, traced.outer[b].at);
        a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0]))
    })?;
    let corners: Vec<[f64; 2]> = (0..count).map(|i| traced.outer[(first + i) % count].at).collect();
    let edges = (0..count)
        .map(|i| {
            let id = traced.outer[(first + i) % count].edge?;
            let (from, to) = (corners[i], corners[(i + 1) % count]);
            let (level, upright) = ((from[1] - to[1]).abs() <= TOLERANCE, (from[0] - to[0]).abs() <= TOLERANCE);
            // Going round counter-clockwise, the outside is on the right.
            let side = match (level, upright) {
                (true, false) if to[0] > from[0] => Side::MinY,
                (true, false) => Side::MaxY,
                (false, true) if to[1] > from[1] => Side::MaxX,
                (false, true) => Side::MinX,
                _ => return None,
            };
            Some(Edge { id, side })
        })
        .collect();
    let lines = (0..count).map(|i| traced.outer[(first + i) % count].edge).collect();
    let extent = corners.iter().skip(1).fold(Rect { min: corners[0], max: corners[0] }, |r, p| Rect {
        min: [r.min[0].min(p[0]), r.min[1].min(p[1])],
        max: [r.max[0].max(p[0]), r.max[1].max(p[1])],
    });
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    match squared {
        Some((x, y, n)) => {
            for (px, py, pz) in [(extent.min[0], extent.min[1], 0.0), (extent.max[0], extent.max[1], depth)] {
                let mut point = plane.origin;
                point[x.0] += x.1 * px;
                point[y.0] += y.1 * py;
                point[n.0] += n.1 * pz;
                for k in 0..3 {
                    lo[k] = lo[k].min(point[k]);
                    hi[k] = hi[k].max(point[k]);
                }
            }
        }
        // Turned, the box it fits in has to be found from all eight corners.
        None => {
            for (px, py, pz) in [extent.min[0], extent.max[0]].into_iter().flat_map(|px| [extent.min[1], extent.max[1]].into_iter().flat_map(move |py| [0.0, depth].map(|pz| (px, py, pz)))) {
                for k in 0..3 {
                    let at = plane.origin[k] + plane.x_axis[k] * px + plane.y_axis[k] * py + normal[k] * pz;
                    lo[k] = lo[k].min(at);
                    hi[k] = hi[k].max(at);
                }
            }
        }
    }
    let (x, y, n) = squared.unwrap_or(((0, 1.0), (1, 1.0), (2, 1.0)));
    Some(Part {
        id,
        name: panel.name.clone(),
        corners,
        edges,
        lines,
        holes: traced.holes,
        extent,
        thickness: material.thickness,
        clearances: [Fit::Press, Fit::Snug, Fit::Loose].map(|fit| material.clearance(fit)),
        lo,
        hi,
        squared: squared.is_some(),
        normal: n.0,
        axes: [x, y],
        origin: plane.origin,
        upright,
        features: Vec::new(),
        slots: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::History;
    use crate::boxes::{BoxShape, FloorFit};
    use crate::model::Plane;
    use crate::outline::signed_area;
    use crate::session::new_design;

    fn boxed(w: f64, l: f64, h: f64, t: f64, floor: FloorFit) -> History {
        let mut design = new_design();
        let material = design.document().materials[0].id;
        design.set_material_numbers(material, t, 0.15).unwrap();
        design.add_box(BoxShape { a: [0.0, 0.0], b: [w, l], height: h, floor, raised: 0.0 }).unwrap();
        design.end_stroke();
        design
    }

    /// Whether a point is inside a polygon. Points are never tested on an edge.
    fn inside(polygon: &[[f64; 2]], p: [f64; 2]) -> bool {
        let mut within = false;
        for i in 0..polygon.len() {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                within = !within;
            }
        }
        within
    }

    /// How many panels fill a point in space, going by their jointed outlines.
    fn panels_at(design: &History, built: &Built, point: [f64; 3]) -> usize {
        let document = design.document();
        document
            .panels
            .iter()
            .filter(|panel| {
                let sketch = document.sketch(panel.sketch).unwrap();
                let t = document.material(panel.material).unwrap().thickness;
                let (plane, n) = (sketch.plane, sketch.plane.normal());
                let d = [0, 1, 2].map(|k| point[k] - plane.origin[k]);
                let dot = |axis: [f64; 3]| d[0] * axis[0] + d[1] * axis[1] + d[2] * axis[2];
                let depth = match panel.thickness_side {
                    ThicknessSide::Positive => dot(n),
                    ThicknessSide::Negative => -dot(n),
                };
                let outline = built.outline(panel.id).unwrap().as_ref().unwrap();
                let at = [dot(plane.x_axis), dot(plane.y_axis)];
                depth > 0.0 && depth < t && inside(&outline.outer, at) && !outline.holes.iter().any(|hole| inside(hole, at))
            })
            .count()
    }

    #[test]
    fn a_jointed_box_fills_its_shell_exactly_once_everywhere() {
        // Sample the whole box on a fine grid that never lands on a face. In
        // the shell there must be exactly one panel; in the hollow, none. This
        // covers every finger and the corners where three panels meet.
        for floor in [FloorFit::Under, FloorFit::Inside] {
            for (w, l, h, t) in [(60.0, 44.0, 30.0, 3.0), (40.0, 52.0, 26.0, 6.0), (31.0, 29.5, 17.0, 1.5), (90.0, 40.0, 40.0, 4.3)] {
                let design = boxed(w, l, h, t, floor);
                let built = build(design.document());
                let step = 0.73;
                let (mut x, mut wrong) = (0.11, 0);
                while x < w {
                    let mut y = 0.13;
                    while y < l {
                        let mut z = 0.17;
                        while z < h {
                            let hollow = x > t && x < w - t && y > t && y < l - t && z > t;
                            let expected = usize::from(!hollow);
                            if panels_at(&design, &built, [x, y, z]) != expected {
                                wrong += 1;
                            }
                            z += step;
                        }
                        y += step;
                    }
                    x += step;
                }
                assert_eq!(wrong, 0, "{floor:?} {w}×{l}×{h} in {t} mm");
            }
        }
    }

    #[test]
    fn a_box_with_walls_on_its_floor_has_eight_finger_joints() {
        let design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let built = build(design.document());
        assert_eq!(built.joints.len(), 8);
        assert!(built.joints.iter().all(|j| j.meeting == Meeting::Corner && j.kind == Made::Finger && !j.chosen && j.problem.is_none()));
        let between = |p: &str, q: &str| built.joints.iter().find(|j| j.names == [p, q]).unwrap_or_else(|| panic!("no joint {p} / {q}"));
        // The side walls end against the front and back walls; every wall ends on the floor.
        let corner = between("Left wall", "Front wall");
        assert_eq!((corner.length, corner.finger_count), (77.0, 9));
        assert!((corner.finger_width - 77.0 / 9.0).abs() < 1e-12);
        assert_eq!(corner.line, [[1.5, 1.5, 3.0], [1.5, 1.5, 80.0]]);
        let foot = between("Front wall", "Floor");
        assert_eq!((foot.length, foot.finger_count), (200.0, 23));
        assert_eq!(between("Right wall", "Floor").length, 114.0);
        // Each joint names the edge of each panel that lies along it.
        assert!(built.joints.iter().all(|j| j.edges.iter().all(Option::is_some)));
    }

    #[test]
    fn fingers_are_odd_in_number_near_three_thicknesses_wide_and_never_thinner_than_the_material() {
        for thickness in [1.5, 3.0, 4.3, 6.0, 12.0] {
            let mut length = 3.0 * thickness;
            while length < 900.0 {
                let count = fingers(length, thickness, None, None).unwrap();
                let width = length / f64::from(count);
                assert!(count >= 3 && count % 2 == 1, "{length} in {thickness}: {count}");
                assert!(width >= thickness - 1e-9, "{length} in {thickness}: fingers {width} wide");
                if length >= 15.0 * thickness {
                    assert!((width / thickness - 3.0).abs() < 0.7, "{length} in {thickness}: fingers {width} wide");
                }
                length += 3.7;
            }
        }
        assert_eq!(fingers(90.0, 3.0, None, None), Ok(11));
        assert_eq!(fingers(90.0, 3.0, Some(15.0), None), Ok(7));
        assert_eq!(fingers(90.0, 3.0, Some(0.5), None), Ok(29), "an aim narrower than the material is held to its thickness");
        assert_eq!(fingers(90.0, 3.0, Some(500.0), None), Ok(3));
        assert_eq!(fingers(90.0, 3.0, Some(15.0), Some(11)), Ok(11), "a count wins over a width");
        assert!(fingers(8.9, 3.0, None, None).unwrap_err().contains("too short"));
        assert!(fingers(90.0, 3.0, None, Some(31)).unwrap_err().contains("narrower than the material"));
    }

    #[test]
    fn the_panel_that_carries_on_keeps_the_corners_and_tabs_are_one_thickness_long() {
        let design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let built = build(design.document());
        let outline = |name: &str| {
            let panel = design.document().panels.iter().find(|p| p.name == name).unwrap();
            built.outline(panel.id).unwrap().clone().unwrap().outer
        };
        let reach = |points: &[[f64; 2]]| {
            let low = [0, 1].map(|k| points.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min));
            let high = [0, 1].map(|k| points.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max));
            (low, high)
        };
        // The floor only loses notches: it keeps its size and its four corners.
        let floor = outline("Floor");
        assert_eq!(reach(&floor), ([0.0, 0.0], [200.0, 120.0]));
        for corner in [[0.0, 0.0], [200.0, 0.0], [200.0, 120.0], [0.0, 120.0]] {
            assert!(floor.contains(&corner));
        }
        assert!(signed_area(&floor) < 200.0 * 120.0);
        // A front wall grows tabs down into the floor and loses notches at each end.
        let front = outline("Front wall");
        assert_eq!(reach(&front), ([0.0, 0.0], [200.0, 80.0]));
        // A side wall grows tabs at both ends and at its foot.
        let left = outline("Left wall");
        assert_eq!(reach(&left), ([0.0, 0.0], [120.0, 80.0]));
        // Fingers neither add nor remove material overall: the five panels
        // still hold exactly the shell's volume.
        let total: f64 = ["Floor", "Front wall", "Back wall", "Left wall", "Right wall"].iter().map(|n| signed_area(&outline(n)) * 3.0).sum();
        let shell = 200.0 * 120.0 * 80.0 - 194.0 * 114.0 * 77.0;
        assert!((total - shell).abs() < 1e-6, "{total} vs {shell}");
        // Every outline is a simple counter-clockwise loop of square corners.
        for name in ["Floor", "Front wall", "Left wall"] {
            let points = outline(name);
            assert!(signed_area(&points) > 0.0);
            for i in 0..points.len() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                assert!((a[0] == b[0]) != (a[1] == b[1]), "{name}: an edge that is not square, or has no length");
            }
        }
    }

    #[test]
    fn clearance_widens_the_notches_and_leaves_the_tabs_alone() {
        let mut design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let area = |design: &History, name: &str| {
            let built = build(design.document());
            let panel = design.document().panels.iter().find(|p| p.name == name).unwrap();
            signed_area(&built.outline(panel.id).unwrap().as_ref().unwrap().outer)
        };
        let (floor, left) = (area(&design, "Floor"), area(&design, "Left wall"));
        let material = design.document().materials[0].id;
        design.set_material_clearance(material, 0.1).unwrap();
        // The floor has notches for four walls: 11 + 11 along its width and 6 + 6 along its length.
        let notches = 2.0 * 11.0 + 2.0 * 6.0;
        assert!((floor - area(&design, "Floor") - notches * 0.1 * 3.0).abs() < 1e-9);
        // The left wall has only tabs.
        assert_eq!(area(&design, "Left wall"), left);
        assert_eq!(design.next_undo(), Some("Change joint clearance"));
        assert_eq!(design.set_material_clearance(material, 1.5).unwrap_err().to_string(), "Joint clearance must be between -1 and 1 mm");
        assert!(design.set_material_clearance(material, f64::NAN).is_err());
        design.set_material_clearance(material, -0.05).unwrap();
        assert!(area(&design, "Floor") > floor);
    }

    #[test]
    fn each_joint_is_cut_with_the_room_its_own_fit_needs() {
        let mut design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        let (floor, front, left) = (ids[0], ids[1], ids[3]);
        let area = |design: &History, panel: PanelId| signed_area(&build(design.document()).outline(panel).unwrap().as_ref().unwrap().outer);
        let material = design.document().materials[0].id;
        design.set_material_fits(material, -0.1, 0.0, 0.2).unwrap();
        assert_eq!(design.next_undo(), Some("Change fit"));
        let (plain_floor, plain_front) = (area(&design, floor), area(&design, front));

        // The front wall's foot, made loose: its 11 notches in the floor each widen by 0.2.
        design.set_joints_fit(&[[floor, front]], Fit::Loose).unwrap();
        assert_eq!(design.next_undo(), Some("Change fit"));
        assert!((plain_floor - area(&design, floor) - 11.0 * 0.2 * 3.0).abs() < 1e-9);
        assert_eq!(area(&design, front), plain_front, "tabs stay as drawn");
        let built = build(design.document());
        let foot = built.joints.iter().find(|j| j.panels == [front, floor]).unwrap();
        assert_eq!((foot.fit, foot.kind, foot.finger_count, foot.chosen), (Fit::Loose, Made::Finger, 23, true));
        assert!(built.joints.iter().filter(|j| j.panels != [front, floor]).all(|j| j.fit == Fit::Snug));

        // A press fit narrows them instead, and the fit survives a change of fingers.
        design.set_joints_fit(&[[front, floor]], Fit::Press).unwrap();
        assert!((area(&design, floor) - plain_floor - 11.0 * 0.1 * 3.0).abs() < 1e-9);
        design.set_joint(front, floor, JointKind::Finger, None, Some(11)).unwrap();
        assert_eq!(build(design.document()).joints.iter().find(|j| j.panels == [front, floor]).unwrap().fit, Fit::Press);

        // Several at once are one step; a joint that is not there is refused.
        let before = design.undo_labels().count();
        design.set_joints_fit(&[[left, floor], [left, front], [front, floor]], Fit::Press).unwrap();
        assert_eq!((design.undo_labels().count(), design.next_undo()), (before + 1, Some("Change fits")));
        design.set_joints_fit(&[[left, floor]], Fit::Press).unwrap();
        assert_eq!(design.undo_labels().count(), before + 1, "nothing changed, so nothing to undo");
        assert!(design.set_joints_fit(&[[ids[1], ids[2]]], Fit::Loose).is_err());
        assert_eq!(design.set_material_fits(material, 0.0, 0.0, 1.5).unwrap_err().to_string(), "Joint clearance must be between -1 and 1 mm");
    }

    #[test]
    fn a_joint_can_be_set_to_butt_or_given_a_finger_width_or_count_and_undone() {
        let mut design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        let (floor, front, back, left, right) = (ids[0], ids[1], ids[2], ids[3], ids[4]);
        let joint = |design: &History, p: PanelId, q: PanelId| {
            build(design.document()).joints.into_iter().find(|j| j.panels == [p, q]).unwrap()
        };
        let plain = build(design.document());

        // Either order of the two panels names the joint.
        design.set_joint(front, left, JointKind::Butt, None, None).unwrap();
        let butt = joint(&design, left, front);
        assert_eq!((butt.kind, butt.chosen, butt.finger_count), (Made::Butt, true, 0));
        let record = design.document().joints[0].clone();
        assert_eq!((record.a.panel, record.b.panel), (left, front));
        assert!(record.a.edge.is_some() && record.b.edge.is_some());
        // The other seven joints are untouched.
        assert_eq!(build(design.document()).joints.iter().filter(|j| j.kind == Made::Finger).count(), 7);

        design.set_joint(left, front, JointKind::Finger, Some(30.0), None).unwrap();
        assert_eq!(joint(&design, left, front).finger_count, 3);
        design.set_joint(left, front, JointKind::Finger, None, Some(5)).unwrap();
        assert_eq!(joint(&design, left, front).finger_count, 5);
        assert_eq!(design.document().joints.len(), 1, "one record per pair of panels");
        // Asking for the same again is not an edit.
        design.set_joint(left, front, JointKind::Finger, None, Some(5)).unwrap();
        assert_eq!(design.undo_labels().filter(|l| *l == "Change joint").count(), 3);

        // Refusals change nothing.
        let before = design.document().clone();
        assert_eq!(design.set_joint(left, front, JointKind::Finger, None, Some(4)).unwrap_err().to_string(), "Finger count must be an odd number, 3 or more");
        assert_eq!(design.set_joint(left, front, JointKind::Finger, Some(0.0), None).unwrap_err().to_string(), "Finger width must be greater than zero");
        assert_eq!(design.set_joint(left, right, JointKind::Butt, None, None).unwrap_err().to_string(), "Those two panels do not meet");
        assert_eq!(design.document(), &before);
        let _ = (floor, back);

        // More fingers than fit is shown as a problem, and the joint is made butt.
        design.set_joint(left, front, JointKind::Finger, None, Some(51)).unwrap();
        let narrow = joint(&design, left, front);
        assert_eq!(narrow.kind, Made::Butt);
        assert!(narrow.problem.as_deref().unwrap().contains("narrower than the material"));
        let warnings = crate::flat::flat(design.document()).warnings;
        assert_eq!(warnings, ["Left wall and Front wall are butt-jointed. That many fingers would each be narrower than the material is thick"]);

        for _ in 0..4 {
            design.undo();
        }
        assert!(design.document().joints.is_empty());
        assert_eq!(build(design.document()), plain);
    }

    #[test]
    fn a_joint_follows_its_panels_and_goes_when_one_is_deleted() {
        let mut design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        let (floor, front, left) = (ids[0], ids[1], ids[3]);
        design.set_joint(left, front, JointKind::Finger, None, Some(5)).unwrap();
        design.set_joint(front, floor, JointKind::Butt, None, None).unwrap();

        // Resizing the box keeps both choices.
        let all: [PanelId; 5] = ids.clone().try_into().unwrap();
        design.set_box(all, BoxShape { a: [0.0, 0.0], b: [300.0, 150.0], height: 120.0, floor: FloorFit::Under, raised: 0.0 }, false).unwrap();
        let built = build(design.document());
        let corner = built.joints.iter().find(|j| j.panels == [left, front]).unwrap();
        assert_eq!((corner.finger_count, corner.length), (5, 117.0));
        assert_eq!(built.joints.iter().find(|j| j.panels == [front, floor]).unwrap().kind, Made::Butt);

        // The design saves and reopens with its joints.
        let text = crate::file::to_json(design.document()).unwrap();
        assert_eq!(&crate::file::from_json(&text).unwrap(), design.document());

        // Deleting the front wall takes both of its joints' records, and undo brings them back.
        let before = design.document().clone();
        design.delete_panel(front).unwrap();
        assert!(design.document().joints.is_empty());
        assert_eq!(build(design.document()).joints.len(), 5);
        design.undo();
        assert_eq!(design.document(), &before);
    }

    #[test]
    fn panels_that_only_come_close_are_not_jointed() {
        let mut design = new_design();
        design.add_panel([0.0, 0.0], [100.0, 60.0]).unwrap();
        design.end_stroke();
        // An upright panel beside the floor, flush with its edge, meets it at a corner.
        design.add_panel_on(Plane::facing_front(0.0), [0.0, 0.0], [100.0, 40.0]).unwrap();
        design.end_stroke();
        let built = build(design.document());
        assert_eq!(built.joints.len(), 1);
        assert_eq!((built.joints[0].names.clone(), built.joints[0].meeting), (["Panel 1".to_owned(), "Panel 2".to_owned()], Meeting::Corner));
        // One standing a millimeter away, and one lying parallel, meet nothing.
        design.add_panel_on(Plane::facing_front(-10.0), [0.0, 0.0], [100.0, 40.0]).unwrap();
        design.end_stroke();
        design.add_panel([0.0, 200.0], [100.0, 260.0]).unwrap();
        design.end_stroke();
        assert_eq!(build(design.document()).joints.len(), 1);
    }

    /// A 200 × 120 × 80 box with a divider across it, 54 mm high, 60 mm back.
    fn divided(t: f64) -> (History, PanelId) {
        let mut design = boxed(200.0, 120.0, 80.0, t, FloorFit::Under);
        let across = Plane { origin: [0.0, 60.0, 0.0], ..Plane::facing_front(60.0) };
        let divider = design.add_panel_on(across, [t, t], [200.0 - t, t + 54.0]).unwrap();
        design.end_stroke();
        (design, divider)
    }

    #[test]
    fn a_panel_ending_against_a_face_gets_tabs_through_slots() {
        let (design, divider) = divided(3.0);
        let built = build(design.document());
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        let (floor, left) = (ids[0], ids[3]);
        // It meets the floor and both side walls at tees, on top of the box's eight corners.
        assert_eq!(built.joints.len(), 11);
        let tees: Vec<&JointView> = built.joints.iter().filter(|j| j.meeting == Meeting::Tee).collect();
        assert_eq!(tees.len(), 3);
        assert!(tees.iter().all(|j| j.panels[0] == divider && j.kind == Made::TabSlot && j.problem.is_none() && j.edges[1].is_none()));
        let foot = tees.iter().find(|j| j.panels[1] == floor).unwrap();
        assert_eq!((foot.length, foot.finger_count), (194.0, 21));

        // The floor gains one slot per tab: 10 of them, each as wide as the divider is thick.
        let floor_outline = built.outline(floor).unwrap().as_ref().unwrap();
        assert_eq!(floor_outline.holes.len(), 10);
        for hole in &floor_outline.holes {
            assert!(signed_area(hole) < 0.0, "a hole runs clockwise");
            let ys: Vec<f64> = hole.iter().map(|p| p[1]).collect();
            assert_eq!((ys.iter().copied().fold(f64::INFINITY, f64::min), ys.iter().copied().fold(f64::NEG_INFINITY, f64::max)), (57.0, 60.0));
            assert!((signed_area(hole).abs() - 194.0 / 21.0 * 3.0).abs() < 1e-9);
        }
        // Each side wall gains slots where the divider's ends come through: 54 mm gives 7 fingers, so 3 tabs.
        assert_eq!(built.outline(left).unwrap().as_ref().unwrap().holes.len(), 3);
        // The divider grows tabs on three sides and keeps its top edge straight.
        let shape = &built.outline(divider).unwrap().as_ref().unwrap().outer;
        assert_eq!(shape.len(), 4 + 4 * (10 + 3 + 3));
        let reach = |k: usize| (shape.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min), shape.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max));
        assert_eq!((reach(0), reach(1)), ((0.0, 200.0), (0.0, 57.0)));
    }

    #[test]
    fn a_divided_box_fills_its_space_exactly_once_everywhere() {
        for t in [3.0, 6.0, 1.5] {
            let (design, _) = divided(t);
            let doc = design.document();
            let built = build(doc);
            // Where the panels were drawn, as plain slabs.
            let slabs: Vec<_> = doc.panels.iter().map(|p| space_of(doc, p.id).unwrap()).collect();
            let drawn = |p: [f64; 3]| slabs.iter().filter(|(lo, hi)| (0..3).all(|k| p[k] > lo[k] && p[k] < hi[k])).count();
            let step = 0.83;
            let (mut x, mut wrong) = (0.11, 0);
            while x < 200.0 {
                // Fine across the divider and near the walls; coarse in the open middle.
                let mut y = 0.13;
                while y < 120.0 {
                    let mut z = 0.17;
                    while z < 80.0 {
                        let point = [x, y, z];
                        // Jointed, every point of the drawn panels belongs to exactly one panel,
                        // and tabs only ever go into space another panel already filled.
                        if panels_at(&design, &built, point) != usize::from(drawn(point) > 0) {
                            wrong += 1;
                        }
                        z += step;
                    }
                    y += if (y - 58.5).abs() < 6.0 || !(8.0..=112.0).contains(&y) { step } else { 7.0 * step };
                }
                x += step;
            }
            assert_eq!(wrong, 0, "{t} mm");
        }
    }

    #[test]
    fn slots_take_the_clearance_on_every_side_and_survive_kerf() {
        let (mut design, _) = divided(3.0);
        let floor = design.document().panels[0].id;
        let slot = |design: &History| {
            let built = build(design.document());
            let hole = built.outline(floor).unwrap().as_ref().unwrap().holes[0].clone();
            let span = |k: usize| hole.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max) - hole.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
            [span(0), span(1)]
        };
        let tight = slot(&design);
        let material = design.document().materials[0].id;
        design.set_material_clearance(material, 0.1).unwrap();
        let eased = slot(&design);
        assert!((eased[0] - tight[0] - 0.1).abs() < 1e-9 && (eased[1] - tight[1] - 0.1).abs() < 1e-9);
        // In the cut file each slot is drawn one kerf smaller, so that it cuts to size.
        let flat = crate::flat::flat(design.document());
        assert!(flat.warnings.is_empty(), "{:?}", flat.warnings);
        let part = flat.sheets.iter().flat_map(|s| &s.parts).find(|p| p.name == "Floor").unwrap();
        assert_eq!(part.cuts.len(), 11, "ten slots, then the outside");
        let first = &part.cuts[0];
        let across = first.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max) - first.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        assert!((across - (3.1 - 0.15)).abs() < 1e-6, "{across}");
    }

    #[test]
    fn a_tee_too_close_to_an_edge_or_set_to_butt_cuts_nothing() {
        let mut design = new_design();
        let floor = design.add_panel([0.0, 0.0], [100.0, 60.0]).unwrap();
        design.end_stroke();
        // Standing on the floor 2 mm in from its front edge: under one thickness.
        let near = Plane { origin: [0.0, 5.0, 3.0], ..Plane::facing_front(5.0) };
        let wall = design.add_panel_on(near, [10.0, 0.0], [90.0, 40.0]).unwrap();
        design.end_stroke();
        let built = build(design.document());
        assert_eq!((built.joints[0].meeting, built.joints[0].kind), (Meeting::Tee, Made::Butt));
        assert_eq!(built.joints[0].problem.as_deref(), Some("It is too close to the edge of Panel 1 to cut slots"));
        assert!(built.outline(floor).unwrap().as_ref().unwrap().holes.is_empty());
        // Moved back to stand 3 mm in, it is jointed.
        design.move_panel(wall, [0.0, 1.0, 0.0], false).unwrap();
        let built = build(design.document());
        assert_eq!((built.joints[0].kind, built.joints[0].finger_count), (Made::TabSlot, 9));
        assert_eq!(built.outline(floor).unwrap().as_ref().unwrap().holes.len(), 4);
        // Chosen as butt, nothing is cut and there is no warning.
        design.set_joint(wall, floor, JointKind::Butt, None, None).unwrap();
        let built = build(design.document());
        assert_eq!((built.joints[0].kind, built.joints[0].problem.clone()), (Made::Butt, None));
        assert_eq!(built.outline(wall).unwrap().as_ref().unwrap().outer.len(), 4);
        assert!(crate::flat::flat(design.document()).warnings.is_empty());
    }

    /// A 200 × 120 × 80 box with two dividers crossing in it: one across, one front to back.
    fn crossed(t: f64) -> (History, PanelId, PanelId) {
        let mut design = boxed(200.0, 120.0, 80.0, t, FloorFit::Under);
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        let across = design.add_divider_reaching(ids[3], [t, 50.0, 30.0], true).unwrap();
        design.set_panel_size(across, 1.0, 54.0).unwrap();
        design.end_stroke();
        let along = design.add_divider_reaching(ids[1], [70.0, t, 30.0], true).unwrap();
        design.set_panel_size(along, 1.0, 54.0).unwrap();
        design.end_stroke();
        (design, across, along)
    }

    #[test]
    fn dividers_that_cross_are_each_slotted_half_way() {
        let (design, across, along) = crossed(3.0);
        let built = build(design.document());
        let lap = built.joints.iter().find(|j| j.meeting == Meeting::Cross).unwrap();
        // The earlier divider is slotted from above; the later one drops onto it.
        assert_eq!((lap.panels, lap.kind, lap.length), ([across, along], Made::HalfLap, 54.0));
        assert_eq!(lap.line, [[70.0, 50.0, 3.0], [70.0, 50.0, 57.0]]);
        assert!(lap.problem.is_none() && !lap.chosen);
        // Each is jointed to the floor and its two walls as well: 8 corners, 6 tees, 1 crossing.
        assert_eq!(built.joints.len(), 15);
        assert!(built.joints.iter().all(|j| j.problem.is_none()));

        let outer = |id: PanelId| built.outline(id).unwrap().as_ref().unwrap().outer.clone();
        let slot = |points: &[[f64; 2]], from_above: bool| {
            // The slot's two inner corners: at mid height, 27 mm above the divider's foot at 3.
            let inner: Vec<[f64; 2]> = points.iter().copied().filter(|p| (p[1] - 30.0).abs() < 1e-9).collect();
            assert_eq!(inner.len(), 2, "one slot reaching mid height");
            let open_at = if from_above { 57.0 } else { 3.0 };
            assert!(points.iter().any(|p| p[0] == inner[0][0] && p[1] == open_at));
            (inner[0][0].min(inner[1][0]), inner[0][0].max(inner[1][0]))
        };
        // The slot in each is as wide as the other is thick, where the other passes.
        assert_eq!(slot(&outer(across), true), (68.5, 71.5));
        assert_eq!(slot(&outer(along), false), (48.5, 51.5));
        // The one slotted from below has no tab into the floor where its slot opens, and the floor no slot for one.
        let foot = built.joints.iter().find(|j| j.panels[0] == along && j.names[1] == "Floor").unwrap();
        assert_eq!(foot.kind, Made::TabSlot);
        let tabs_down = outer(along).iter().filter(|p| p[1] == 0.0).count() / 2;
        assert_eq!(tabs_down, 5, "six tabs along 114 mm, less the one where the slot is");
        assert!(crate::flat::flat(design.document()).warnings.is_empty());
    }

    /// A 120 × 90 × 50 box in 3 mm material with one divider each way, then
    /// recut: the floor, the front and back walls, the side walls and the
    /// dividers each in a material of their own thickness.
    fn mixed(floor: f64, ends: f64, sides: f64, dividers: f64) -> History {
        let shape = BoxShape { a: [0.0, 0.0], b: [120.0, 90.0], height: 50.0, floor: FloorFit::Under, raised: 0.0 };
        let mut design = crate::sample::divided_box(shape, 3.0, 0.15, 1, 1).unwrap();
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        let first = crate::library::LibraryEntry::of(&design.document().materials[0]);
        for (thickness, panels) in [(floor, &ids[..1]), (ends, &ids[1..3]), (sides, &ids[3..5]), (dividers, &ids[5..])] {
            let entry = crate::library::LibraryEntry { name: format!("Stock {thickness}"), thickness, ..first.clone() };
            let material = design.add_material(&entry).unwrap();
            design.set_panels_material(panels, material).unwrap();
        }
        design
    }

    #[test]
    fn a_box_of_mixed_thicknesses_fills_its_space_exactly_once_everywhere() {
        // Wherever a panel was drawn there is exactly one panel once jointed,
        // and nowhere else is there any: every tab is as long as the panel it
        // goes into is thick, and every notch and slot as the panel it takes.
        for (floor, ends, sides, dividers) in [(6.0, 3.0, 3.0, 3.0), (3.0, 6.0, 3.0, 4.5), (2.8, 5.9, 4.4, 3.2), (6.0, 3.0, 4.5, 1.5)] {
            let design = mixed(floor, ends, sides, dividers);
            let doc = design.document();
            let built = build(doc);
            assert!(built.joints.iter().all(|j| j.problem.is_none()), "{:?}", built.joints.iter().filter_map(|j| j.problem.clone()).collect::<Vec<_>>());
            let slabs: Vec<_> = doc.panels.iter().map(|p| space_of(doc, p.id).unwrap()).collect();
            let drawn = |p: [f64; 3]| slabs.iter().filter(|(lo, hi)| (0..3).all(|k| p[k] > lo[k] && p[k] < hi[k])).count();
            let top = slabs.iter().map(|(_, hi)| hi[2]).fold(0.0, f64::max);
            let (step, mut wrong, mut filled) = (0.71, 0, 0);
            let mut x: f64 = -11.89;
            while x < 132.0 {
                let mut y: f64 = -11.87;
                while y < 102.0 {
                    let mut z: f64 = -11.83;
                    while z < top + 1.0 {
                        let point = [x, y, z];
                        let there = panels_at(&design, &built, point);
                        filled += there;
                        if there != usize::from(drawn(point) > 0) {
                            wrong += 1;
                        }
                        z += step;
                    }
                    y += step;
                }
                x += step;
            }
            assert!(filled > 10_000, "the box was sampled");
            assert_eq!(wrong, 0, "floor {floor}, ends {ends}, sides {sides}, dividers {dividers}");
        }
    }

    #[test]
    fn between_two_thicknesses_each_side_is_sized_by_the_other() {
        // A 3 mm divider standing in a 6 mm floor between 4 mm walls.
        let design = mixed(6.0, 4.0, 4.0, 3.0);
        let doc = design.document();
        let built = build(doc);
        let outline_of = |name: &str| {
            let panel = doc.panels.iter().find(|p| p.name == name).unwrap();
            (rect_of(doc.sketch(panel.sketch).unwrap()).unwrap(), built.outline(panel.id).unwrap().as_ref().unwrap().clone())
        };
        // The divider's tabs reach 6 mm down through the floor and 4 mm out through each wall.
        let (rect, divider) = outline_of("Divider");
        let reach = |pick: fn(&[f64; 2]) -> f64| divider.outer.iter().map(pick).fold(f64::NAN, f64::max);
        assert!((reach(|p| -p[1]) - (6.0 - rect.min[1])).abs() < 1e-9, "down through the floor");
        assert!((reach(|p| p[0]) - (rect.max[0] + 4.0)).abs() < 1e-9, "out through a wall");
        // The slots it stands in are 3 mm wide, in the floor and in the walls.
        for carrier in ["Floor", "Left wall", "Right wall"] {
            let (_, outline) = outline_of(carrier);
            let narrow: Vec<f64> = outline
                .holes
                .iter()
                .map(|hole| {
                    let span = |k: usize| hole.iter().map(|p| p[k]).fold(f64::MIN, f64::max) - hole.iter().map(|p| p[k]).fold(f64::MAX, f64::min);
                    span(0).min(span(1))
                })
                .collect();
            assert!(narrow.iter().any(|w| (w - 3.0).abs() < 1e-9), "{carrier}: {narrow:?}");
        }
        // Fingers at a corner are counted from the thicker of the two panels.
        let foot = built.joints.iter().find(|j| j.names == ["Front wall", "Floor"]).unwrap();
        assert_eq!(foot.finger_count, fingers(foot.length, 6.0, None, None).unwrap());
    }

    #[test]
    fn a_box_with_crossing_dividers_fills_its_space_exactly_once_everywhere() {
        for t in [3.0, 6.0] {
            let (design, _, _) = crossed(t);
            let doc = design.document();
            let built = build(doc);
            let slabs: Vec<_> = doc.panels.iter().map(|p| space_of(doc, p.id).unwrap()).collect();
            let drawn = |p: [f64; 3]| slabs.iter().filter(|(lo, hi)| (0..3).all(|k| p[k] > lo[k] && p[k] < hi[k])).count();
            let (step, mut wrong, mut both) = (0.83, 0, 0);
            let mut x: f64 = 0.11;
            while x < 200.0 {
                let mut y: f64 = 0.13;
                while y < 120.0 {
                    // Fine near either divider and near the walls; coarse in the open compartments.
                    let near = (x - 70.0).abs() < 8.0 || (y - 50.0).abs() < 8.0 || !(8.0..=112.0).contains(&y) || !(8.0..=192.0).contains(&x);
                    let mut z = 0.17;
                    while z < 80.0 {
                        let point = [x, y, z];
                        // Where the dividers cross, both were drawn; jointed, exactly one is there.
                        both += usize::from(drawn(point) == 2);
                        if panels_at(&design, &built, point) != usize::from(drawn(point) > 0) {
                            wrong += 1;
                        }
                        z += if near { step } else { 9.0 * step };
                    }
                    y += step;
                }
                x += step;
            }
            assert!(both > 100, "the crossing was sampled");
            assert_eq!(wrong, 0, "{t} mm");
        }
    }

    #[test]
    fn which_divider_is_slotted_from_above_can_be_swapped() {
        let (mut design, across, along) = crossed(3.0);
        let before = build(design.document());
        design.set_joint(along, across, JointKind::Finger, None, None).unwrap();
        let built = build(design.document());
        let lap = built.joints.iter().find(|j| j.meeting == Meeting::Cross).unwrap();
        assert_eq!((lap.panels, lap.kind, lap.chosen), ([along, across], Made::HalfLap, true));
        // Now the first divider is slotted from below, so it is the one that gives up a floor tab.
        let tabs_down = |built: &Built, id: PanelId| built.outline(id).unwrap().as_ref().unwrap().outer.iter().filter(|p| p[1] == 0.0).count() / 2;
        assert_eq!((tabs_down(&before, across), tabs_down(&before, along)), (10, 5));
        assert_eq!((tabs_down(&built, across), tabs_down(&built, along)), (9, 6));
        // Asking again in the other order swaps back; undo undoes each.
        design.set_joint(across, along, JointKind::Finger, None, None).unwrap();
        assert_eq!(build(design.document()).joints.iter().find(|j| j.meeting == Meeting::Cross).unwrap().panels, [across, along]);
        design.undo();
        design.undo();
        assert_eq!(build(design.document()), before);
    }

    #[test]
    fn a_divider_that_stops_at_another_is_tabbed_into_it_and_one_that_crosses_is_lapped() {
        let mut design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        let across = design.add_divider(ids[3], [3.0, 50.0, 30.0]).unwrap();
        design.end_stroke();
        // Reaching only as far as the next panel, it stops at the first divider.
        let short = design.add_divider(ids[1], [70.0, 3.0, 30.0]).unwrap();
        design.end_stroke();
        let built = build(design.document());
        assert!(built.joints.iter().all(|j| j.meeting != Meeting::Cross));
        let stop = built.joints.iter().find(|j| j.panels == [short, across]).unwrap();
        assert_eq!((stop.meeting, stop.kind), (Meeting::Tee, Made::TabSlot));
        // Reaching all the way, it crosses.
        design.delete_panel(short).unwrap();
        let long = design.add_divider_reaching(ids[1], [70.0, 3.0, 30.0], true).unwrap();
        let built = build(design.document());
        assert_eq!(built.joints.iter().find(|j| j.meeting == Meeting::Cross).unwrap().panels, [across, long]);
        assert_eq!(crate::scene::scene(design.document()).panels.iter().find(|p| p.id == long).unwrap().size, [114.0, 77.0]);
    }

    #[test]
    fn an_edge_too_short_for_fingers_is_butt_jointed_with_the_reason() {
        let design = boxed(40.0, 40.0, 10.0, 3.0, FloorFit::Under);
        let built = build(design.document());
        // The corners are only 7 mm high: less than three thicknesses.
        let corner = built.joints.iter().find(|j| j.names == ["Left wall", "Front wall"]).unwrap();
        assert_eq!(corner.kind, Made::Butt);
        assert_eq!(corner.problem.as_deref(), Some("This edge is too short for fingers as wide as the material is thick"));
        assert_eq!(built.joints.iter().filter(|j| j.kind == Made::Finger).count(), 4);
        assert_eq!(crate::flat::flat(design.document()).warnings.len(), 4);
    }

    #[test]
    fn a_panel_narrower_than_twice_its_thickness_is_not_jointed_and_says_so() {
        // Walls 5 mm high in 3 mm material: under two thicknesses.
        let design = boxed(100.0, 80.0, 8.0, 3.0, FloorFit::Under);
        let built = build(design.document());
        assert_eq!(built.joints.len(), 8);
        assert!(built.joints.iter().all(|j| j.kind == Made::Butt));
        let foot = built.joints.iter().find(|j| j.names == ["Front wall", "Floor"]).unwrap();
        assert_eq!(foot.problem.as_deref(), Some("Front wall is too narrow to joint: under twice the material thickness"));
        // Nothing is cut into any panel, and the flat parts say why, once.
        assert!(built.outlines.iter().all(|(_, o)| o.as_ref().unwrap().outer.len() == 4));
        let warnings = crate::flat::flat(design.document()).warnings;
        assert_eq!(warnings, ["Front wall, Back wall, Left wall and Right wall are too narrow to joint: under twice the material thickness"]);
        // One narrow panel is named on its own.
        let mut one = new_design();
        one.add_panel([0.0, 0.0], [100.0, 60.0]).unwrap();
        one.end_stroke();
        one.add_panel_on(Plane::facing_front(0.0), [0.0, 0.0], [100.0, 5.0]).unwrap();
        assert_eq!(crate::flat::flat(one.document()).warnings, ["Panel 2 is too narrow to joint: under twice the material thickness"]);

        // At exactly two thicknesses a wall is jointed; a hair under, it is not.
        for (height, jointed) in [(9.0, true), (8.99, false)] {
            let design = boxed(100.0, 80.0, height, 3.0, FloorFit::Under);
            let built = build(design.document());
            let foot = built.joints.iter().find(|j| j.names == ["Front wall", "Floor"]).unwrap();
            assert_eq!(foot.kind == Made::Finger, jointed, "walls {} mm high", height - 3.0);
        }
        // A panel the user made butt by choice carries no warning.
        let mut design = boxed(100.0, 80.0, 40.0, 3.0, FloorFit::Under);
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        design.set_joint(ids[1], ids[0], JointKind::Butt, None, None).unwrap();
        assert!(crate::flat::flat(design.document()).warnings.is_empty());
    }

    #[test]
    fn one_choice_can_be_given_to_many_joints_as_one_undo_step() {
        let mut design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        let (floor, front, left) = (ids[0], ids[1], ids[3]);
        design.set_joint(left, front, JointKind::Finger, Some(15.0), None).unwrap();
        let view = build(design.document()).joints.into_iter().find(|j| j.panels == [left, front]).unwrap();
        assert_eq!((view.asked_width, view.asked_count, view.finger_count), (Some(15.0), None, 5));

        // Every joint on the floor.
        let on_floor: Vec<[PanelId; 2]> = build(design.document()).joints.iter().filter(|j| j.panels.contains(&floor)).map(|j| j.panels).collect();
        assert_eq!(on_floor.len(), 4);
        design.set_joints(&on_floor, JointKind::Finger, Some(15.0), None).unwrap();
        assert_eq!(design.next_undo(), Some("Change joints"));
        let built = build(design.document());
        let counts: Vec<u32> = built.joints.iter().filter(|j| j.panels.contains(&floor)).map(|j| j.finger_count).collect();
        assert_eq!(counts, [13, 13, 7, 7]);
        assert_eq!(design.document().joints.len(), 5);

        // Every joint in the design, including ones already chosen.
        let all: Vec<[PanelId; 2]> = built.joints.iter().map(|j| j.panels).collect();
        design.set_joints(&all, JointKind::Butt, None, None).unwrap();
        assert!(build(design.document()).joints.iter().all(|j| j.kind == Made::Butt && j.chosen));
        assert_eq!(design.document().joints.len(), 8);
        // The same again is not an edit; one bad pair refuses the lot.
        design.set_joints(&all, JointKind::Butt, None, None).unwrap();
        assert_eq!(design.undo_labels().filter(|l| *l == "Change joints").count(), 2);
        let before = design.document().clone();
        let mut bad = all.clone();
        bad.push([ids[3], ids[4]]);
        assert_eq!(design.set_joints(&bad, JointKind::Finger, None, None).unwrap_err().to_string(), "Those two panels do not meet");
        assert_eq!(design.document(), &before);

        design.undo();
        assert_eq!(build(design.document()).joints.iter().filter(|j| j.kind == Made::Butt).count(), 0);
        design.undo();
        assert_eq!(design.document().joints.len(), 1);
    }

    #[test]
    fn every_jointed_part_survives_kerf_compensation_at_its_full_size() {
        for (t, kerf) in [(1.5, 0.1), (3.0, 0.15), (6.0, 0.3), (12.0, 0.2)] {
            let mut design = boxed(200.0, 120.0, 80.0, t, FloorFit::Under);
            let material = design.document().materials[0].id;
            design.set_material_numbers(material, t, kerf).unwrap();
            let flat = crate::flat::flat(design.document());
            assert!(flat.warnings.is_empty(), "{t} mm: {:?}", flat.warnings);
            let parts: Vec<_> = flat.sheets.iter().flat_map(|s| &s.parts).collect();
            assert_eq!(parts.len(), 5);
            // Tabs count toward a part's size: every wall is the full box height.
            let sizes: Vec<[f64; 2]> = parts.iter().map(|p| p.size).collect();
            assert_eq!(sizes, [[200.0, 120.0], [200.0, 80.0], [200.0, 80.0], [120.0, 80.0], [120.0, 80.0]]);
            for part in parts {
                assert_eq!(part.cuts.len(), 1);
                let cut = &part.cuts[0];
                let span = |k: usize| cut.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max) - cut.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
                assert!((span(0) - part.size[0] - kerf).abs() < 1e-6 && (span(1) - part.size[1] - kerf).abs() < 1e-6, "{}", part.name);
            }
        }
    }

    use crate::model::Shape;

    /// A design made by hand: one material `t` thick, and panels with any outline.
    struct Handmade {
        document: Document,
    }

    impl Handmade {
        fn new(t: f64) -> Self {
            let mut document = new_design().document().clone();
            document.materials[0].thickness = t;
            Handmade { document }
        }

        /// Add a panel whose outline is these corners joined by lines, plus any other shapes.
        fn panel(&mut self, name: &str, plane: Plane, side: ThicknessSide, corners: &[[f64; 2]], more: Vec<Shape>) -> PanelId {
            use crate::id::SketchId;
            use crate::model::{Entity, Panel, Sketch};
            let lines = (0..corners.len()).map(|i| Shape::Line { from: corners[i], to: corners[(i + 1) % corners.len()] });
            let sketch = SketchId(self.document.allocate_id());
            let entities = lines.chain(more).map(|shape| Entity { id: EntityId(self.document.allocate_id()), shape }).collect();
            self.document.sketches.push(Sketch { id: sketch, name: format!("{name} outline"), plane, entities });
            let id = PanelId(self.document.allocate_id());
            let material = self.document.materials[0].id;
            self.document.panels.push(Panel { id, name: name.into(), sketch, material, thickness_side: side });
            self.document.validate().unwrap();
            id
        }

        /// How many panels fill a point in space: going by their outlines as
        /// drawn, and going by their outlines with the joints cut.
        fn filled(&self, built: &Built, point: [f64; 3]) -> (usize, usize) {
            let (mut drawn, mut jointed) = (0, 0);
            for panel in &self.document.panels {
                let sketch = self.document.sketch(panel.sketch).unwrap();
                let t = self.document.material(panel.material).unwrap().thickness;
                let (plane, n) = (sketch.plane, sketch.plane.normal());
                let d = [0, 1, 2].map(|k| point[k] - plane.origin[k]);
                let dot = |axis: [f64; 3]| d[0] * axis[0] + d[1] * axis[1] + d[2] * axis[2];
                let depth = if panel.thickness_side == ThicknessSide::Positive { dot(n) } else { -dot(n) };
                if depth <= 0.0 || depth >= t {
                    continue;
                }
                let at = [dot(plane.x_axis), dot(plane.y_axis)];
                let solid = |o: &Outline| inside(&o.outer, at) && !o.holes.iter().any(|hole| inside(hole, at));
                drawn += usize::from(solid(&outline(sketch).unwrap()));
                jointed += usize::from(solid(built.outline(panel.id).unwrap().as_ref().unwrap()));
            }
            (drawn, jointed)
        }

        /// Sample a block of space on a grid that never lands on a face.
        /// Wherever a panel was drawn there must be exactly one panel once
        /// the joints are cut, and nowhere else may there be any.
        fn assert_filled_once(&self, built: &Built, size: [f64; 3]) {
            self.assert_filled_once_by(built, size, 1.37);
        }

        fn assert_filled_once_by(&self, built: &Built, size: [f64; 3], step: f64) {
            let (mut wrong, mut solid) = (0, 0);
            let mut x = -4.89;
            while x < size[0] + 5.0 {
                let mut y = -4.87;
                while y < size[1] + 5.0 {
                    let mut z = -4.83;
                    while z < size[2] + 5.0 {
                        let (drawn, jointed) = self.filled(built, [x, y, z]);
                        // Only panels that cross are drawn through each other.
                        assert!(drawn <= 1 || built.joints.iter().any(|j| j.meeting == Meeting::Cross), "the test's own panels overlap at {x}, {y}, {z}");
                        solid += drawn.min(1);
                        wrong += usize::from(jointed != drawn.min(1));
                        z += step;
                    }
                    y += step;
                }
                x += step;
            }
            assert!(solid > 1000, "the grid found only {solid} points of material");
            assert_eq!(wrong, 0, "points filled by no panel, or by two");
        }
    }

    /// A floor shaped like an L, `w` by `l` overall, with a wall on each of its
    /// six edges up to a box height of `h`, all in material `t` thick. Walls
    /// along X run their edge's full length and walls along Y fit between
    /// them, except at the inside corner, where one wall has to run a
    /// thickness past the corner for the other to end against.
    fn l_shaped_box(t: f64, w: f64, l: f64, h: f64) -> Handmade {
        use ThicknessSide::{Negative, Positive};
        // Where the inside corner is.
        let (a, b) = (w / 2.0, l * 0.6);
        let mut made = Handmade::new(t);
        made.panel("Floor", Plane::ground(), Positive, &[[0.0, 0.0], [w, 0.0], [w, b], [a, b], [a, l], [0.0, l]], vec![]);
        let wall = |from: f64, to: f64| [[from, t], [to, t], [to, h], [from, h]];
        made.panel("Front", Plane::facing_front(0.0), Negative, &wall(0.0, w), vec![]);
        made.panel("Right", Plane::facing_side(w), Negative, &wall(t, b - t), vec![]);
        made.panel("Step", Plane::facing_front(b), Positive, &wall(a - t, w), vec![]);
        made.panel("Inner", Plane::facing_side(a), Negative, &wall(b, l - t), vec![]);
        made.panel("Back", Plane::facing_front(l), Positive, &wall(0.0, a), vec![]);
        made.panel("Left", Plane::facing_side(0.0), Positive, &wall(t, l - t), vec![]);
        made
    }

    #[test]
    fn l_shaped_boxes_of_many_sizes_and_thicknesses_are_jointed_all_round() {
        for t in [1.5, 3.0, 4.3, 6.0] {
            for (w, l, h) in [(120.0, 100.0, 40.0), (200.0, 150.0, 60.0), (90.0, 84.0, 30.0), (61.0, 77.5, 33.0)] {
                let made = l_shaped_box(t, w, l, h);
                let built = build(&made.document);
                assert_eq!(built.joints.len(), 12, "{w} × {l} × {h} in {t} mm");
                assert!(built.joints.iter().all(|j| j.kind == Made::Finger && j.problem.is_none()), "{w} × {l} × {h} in {t} mm: {:#?}", built.joints);
                made.assert_filled_once_by(&built, [w, l, h], 2.93);
            }
        }
    }

    #[test]
    fn walls_on_an_l_shaped_floor_are_finger_jointed_all_round_and_fill_the_box_once() {
        let made = l_shaped_box(3.0, 120.0, 100.0, 40.0);
        let built = build(&made.document);
        let between = |p: &str, q: &str| built.joints.iter().filter(|j| j.names == [p, q]).collect::<Vec<_>>();
        // Six walls on the floor and six corners between walls, the inside corner among them.
        assert_eq!(built.joints.len(), 12);
        assert!(built.joints.iter().all(|j| j.meeting == Meeting::Corner && j.kind == Made::Finger && j.problem.is_none()), "{:#?}", built.joints);
        assert!(built.joints.iter().all(|j| j.edges.iter().all(Option::is_some)));
        // Each wall is jointed along the floor edge it stands on, and no further:
        // the wall at the step runs 3 mm past the inside corner, over open floor.
        assert_eq!(between("Step", "Floor")[0].length, 60.0);
        assert_eq!(between("Step", "Floor")[0].line, [[60.0, 58.5, 1.5], [120.0, 58.5, 1.5]]);
        assert_eq!(between("Inner", "Floor")[0].length, 37.0);
        assert_eq!(between("Inner", "Step")[0].length, 37.0);
        assert_eq!(between("Front", "Floor")[0].finger_count, 13);
        // The floor names six different edges of its own, one for each wall.
        let mut floor_edges: Vec<_> = built.joints.iter().filter(|j| j.names[1] == "Floor").map(|j| j.edges[1].unwrap()).collect();
        floor_edges.sort();
        floor_edges.dedup();
        assert_eq!(floor_edges.len(), 6);
        made.assert_filled_once(&built, [120.0, 100.0, 40.0]);
    }

    #[test]
    fn a_wall_with_a_doorway_and_a_stepped_top_is_jointed_along_each_straight_stretch() {
        use ThicknessSide::{Negative, Positive};
        let mut made = Handmade::new(3.0);
        made.panel("Floor", Plane::ground(), Positive, &[[0.0, 0.0], [90.0, 0.0], [90.0, 50.0], [0.0, 50.0]], vec![]);
        // The front wall has a doorway cut up from its foot and a step in its top.
        let front = [[0.0, 3.0], [30.0, 3.0], [30.0, 20.0], [50.0, 20.0], [50.0, 3.0], [90.0, 3.0], [90.0, 30.0], [45.0, 30.0], [45.0, 40.0], [0.0, 40.0]];
        made.panel("Front", Plane::facing_front(0.0), Negative, &front, vec![]);
        made.panel("Left", Plane::facing_side(0.0), Positive, &[[3.0, 3.0], [50.0, 3.0], [50.0, 40.0], [3.0, 40.0]], vec![]);
        made.panel("Right", Plane::facing_side(90.0), Negative, &[[3.0, 3.0], [50.0, 3.0], [50.0, 30.0], [3.0, 30.0]], vec![]);
        let built = build(&made.document);
        // The front wall meets the floor twice, either side of the doorway, on two edges of its own.
        let feet: Vec<_> = built.joints.iter().filter(|j| j.names == ["Front", "Floor"]).collect();
        assert_eq!(feet.iter().map(|j| (j.length, j.finger_count, j.kind)).collect::<Vec<_>>(), [(30.0, 3, Made::Finger), (40.0, 5, Made::Finger)]);
        assert_ne!(feet[0].edges[0], feet[1].edges[0]);
        assert_eq!(feet[0].edges[1], feet[1].edges[1], "both are along the floor's one front edge");
        // Each side wall is jointed to the front wall for as high as both reach.
        let corner = |side: &str| built.joints.iter().find(|j| j.names == [side, "Front"]).unwrap();
        assert_eq!((corner("Left").length, corner("Left").kind), (37.0, Made::Finger));
        assert_eq!((corner("Right").length, corner("Right").kind), (27.0, Made::Finger));
        assert!(built.joints.iter().all(|j| j.problem.is_none()), "{:#?}", built.joints);
        made.assert_filled_once(&built, [90.0, 50.0, 40.0]);
    }

    #[test]
    fn a_hole_drawn_in_a_panel_is_kept_and_slots_keep_a_thickness_clear_of_it() {
        use ThicknessSide::Positive;
        let floor = [[0.0, 0.0], [100.0, 0.0], [100.0, 80.0], [0.0, 80.0]];
        let divider = [[20.0, 3.0], [80.0, 3.0], [80.0, 30.0], [20.0, 30.0]];
        // A divider stands across the middle of a floor that has a round hole in it.
        let stood = |hole_y: f64| {
            let mut made = Handmade::new(3.0);
            made.panel("Floor", Plane::ground(), Positive, &floor, vec![Shape::Circle { center: [50.0, hole_y], radius: 6.0 }]);
            made.panel("Divider", Plane::facing_front(41.5), Positive, &divider, vec![]);
            made
        };
        // Well clear of the hole: tabs go through slots, and the hole is still there.
        let made = stood(20.0);
        let built = build(&made.document);
        assert_eq!(built.joints.len(), 1);
        assert_eq!((built.joints[0].meeting, built.joints[0].kind, built.joints[0].finger_count), (Meeting::Tee, Made::TabSlot, 7));
        let cut = built.outline(made.document.panels[0].id).unwrap().as_ref().unwrap();
        assert_eq!(cut.holes.len(), 1 + 3);
        assert!(cut.holes[0].len() > 8, "the drawn hole comes first, as drawn");
        made.assert_filled_once(&built, [100.0, 80.0, 30.0]);
        // The divider occupies y from 38.5 to 41.5. A hole whose rim is 2 mm
        // from that leaves less than a thickness beside the middle slot.
        let made = stood(30.5);
        let built = build(&made.document);
        assert_eq!(built.joints[0].kind, Made::Butt);
        assert_eq!(built.joints[0].problem.as_deref(), Some("It is too close to the edge of Floor to cut slots"));
        assert_eq!(built.outline(made.document.panels[0].id).unwrap().as_ref().unwrap().holes.len(), 1);
    }

    #[test]
    fn rounded_top_corners_leave_the_straight_edges_jointed() {
        use ThicknessSide::{Negative, Positive};
        let mut made = Handmade::new(3.0);
        made.panel("Floor", Plane::ground(), Positive, &[[0.0, 0.0], [80.0, 0.0], [80.0, 50.0], [0.0, 50.0]], vec![]);
        // The front wall's top corners are rounded to a 10 mm radius: five lines and two arcs.
        let front = vec![
            Shape::Line { from: [0.0, 3.0], to: [80.0, 3.0] },
            Shape::Line { from: [80.0, 3.0], to: [80.0, 30.0] },
            Shape::Arc { center: [70.0, 30.0], radius: 10.0, start_angle: 0.0, end_angle: 90.0 },
            Shape::Line { from: [70.0, 40.0], to: [10.0, 40.0] },
            Shape::Arc { center: [10.0, 30.0], radius: 10.0, start_angle: 90.0, end_angle: 180.0 },
            Shape::Line { from: [0.0, 30.0], to: [0.0, 3.0] },
        ];
        let id = made.panel("Front", Plane::facing_front(0.0), Negative, &[], front);
        made.panel("Left", Plane::facing_side(0.0), Positive, &[[3.0, 3.0], [50.0, 3.0], [50.0, 40.0], [3.0, 40.0]], vec![]);
        let built = build(&made.document);
        let joint = |p: &str, q: &str| built.joints.iter().find(|j| j.names == [p, q]).unwrap();
        assert_eq!((joint("Front", "Floor").length, joint("Front", "Floor").kind), (80.0, Made::Finger));
        // The side wall is jointed to the front wall's straight edge only, up to where the curve starts.
        assert_eq!((joint("Left", "Front").length, joint("Left", "Front").kind), (27.0, Made::Finger));
        // The curve itself comes through untouched: every point of both arcs is still in the outline.
        let cut = &built.outline(id).unwrap().as_ref().unwrap().outer;
        let on_an_arc = |p: &&[f64; 2]| [[70.0, 30.0], [10.0, 30.0]].iter().any(|c: &[f64; 2]| ((p[0] - c[0]).hypot(p[1] - c[1]) - 10.0).abs() < 1e-9 && p[1] > 30.0 + 1e-9);
        assert!(cut.iter().filter(on_an_arc).count() >= 10);
        made.assert_filled_once(&built, [80.0, 50.0, 40.0]);
    }

    #[test]
    fn dividers_cross_with_a_half_lap_only_where_both_have_a_straight_edge_to_slot() {
        use ThicknessSide::Positive;
        let crossed = |top: Vec<[f64; 2]>| {
            let mut made = Handmade::new(3.0);
            let mut one = vec![[0.0, 0.0], [100.0, 0.0]];
            one.extend(top);
            made.panel("Across", Plane::facing_front(51.5), Positive, &one, vec![]);
            made.panel("Along", Plane::facing_side(48.5), Positive, &[[0.0, 0.0], [100.0, 0.0], [100.0, 30.0], [0.0, 30.0]], vec![]);
            made
        };
        // A step in the first divider's top, well away from the crossing: it
        // is slotted from the lower stretch of its top, down to the middle of the 20 mm they share.
        let made = crossed(vec![[100.0, 20.0], [70.0, 20.0], [70.0, 30.0], [0.0, 30.0]]);
        let built = build(&made.document);
        assert_eq!(built.joints.len(), 1);
        assert_eq!((built.joints[0].meeting, built.joints[0].kind), (Meeting::Cross, Made::HalfLap));
        made.assert_filled_once(&built, [100.0, 100.0, 30.0]);
        // A top that slopes where they cross has no straight edge to slot.
        let made = crossed(vec![[100.0, 30.0], [0.0, 12.0]]);
        let built = build(&made.document);
        assert_eq!((built.joints[0].meeting, built.joints[0].kind), (Meeting::Cross, Made::Butt));
        assert_eq!(built.joints[0].problem.as_deref(), Some("One of them does not have a straight edge to slot where they cross"));
    }

    /// Two walls 40 mm high meeting at an angle, as the test corners are made:
    /// wall A runs up to the inside corner at the origin, wall B away from it.
    fn turned_corner(angle: f64, turned: f64, thickness: f64, clearance: f64) -> Handmade {
        use crate::sample::{TestCorner, test_corners};
        let corner = TestCorner { angle, length: 50.0, marks: 0, turned };
        Handmade { document: test_corners(&[corner], 40.0, thickness, 0.0, clearance).unwrap().document().clone() }
    }

    /// A panel's jointed outline as points in space, on the face it is drawn on.
    fn in_space(made: &Handmade, built: &Built, name: &str) -> Vec<[f64; 3]> {
        let panel = made.document.panels.iter().find(|p| p.name == name).unwrap();
        let plane = made.document.sketch(panel.sketch).unwrap().plane;
        let outline = built.outline(panel.id).unwrap().as_ref().unwrap();
        outline.outer.iter().map(|p| [0, 1, 2].map(|k| plane.origin[k] + plane.x_axis[k] * p[0] + plane.y_axis[k] * p[1])).collect()
    }

    #[test]
    fn how_far_fingers_reach_at_a_corner_follows_from_its_angle() {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        // Square: a finger one thickness long and no cutting back, as at any finger joint.
        assert_eq!(reach_at(90.0, [3.0, 3.0]), Ok([(3.0, 0.0), (3.0, 0.0)]));
        assert_eq!(reach_at(90.0, [3.0, 6.0]), Ok([(6.0, 0.0), (3.0, 0.0)]), "each finger is as long as the other panel is thick");
        // A six-sided box: fingers reach the outside corner, t × tan 30°, and
        // each wall is cut back by half of that between them.
        let [(tip, back), other] = reach_at(120.0, [3.0, 3.0]).unwrap();
        assert!(near(tip, 3.0 * 30f64.to_radians().tan()) && near(back, -tip / 2.0) && other == (tip, back), "{tip} {back}");
        // A three-sided box: fingers stop at the other wall's outside face, t ÷ sin 60°.
        let [(tip, back), _] = reach_at(60.0, [3.0, 3.0]).unwrap();
        assert!(near(tip, 3.0 / 60f64.to_radians().sin()) && back == 0.0);
        // The flattest corner, a twelve-sided box's, still has fingers.
        assert!(reach_at(150.0, [3.0, 3.0]).unwrap()[0].0 > 0.75);
        // Outside the range, and with one wall far thicker than the other, there are none.
        assert!(reach_at(59.0, [3.0, 3.0]).unwrap_err().contains("from 60 to 150 degrees"));
        assert!(reach_at(151.0, [3.0, 3.0]).unwrap_err().contains("They meet at 151 degrees"));
        assert!(reach_at(150.0, [9.0, 3.0]).unwrap_err().contains("too different"));
        // Either side of square the reach changes smoothly: no jump in a part's size.
        let just = |angle: f64| reach_at(angle, [3.0, 4.5]).unwrap();
        for (a, b) in just(89.999).into_iter().zip(just(90.001)) {
            assert!((a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3);
        }
    }

    #[test]
    fn walls_turned_to_each_other_are_finger_jointed_at_every_polygon_angle() {
        // The corner of every regular box from three sides to twelve.
        for sides in 3..=12 {
            let angle = 180.0 - 360.0 / f64::from(sides);
            for (thickness, turned) in [(1.5, 0.0), (3.0, 0.0), (3.0, 17.0), (4.3, 211.0), (6.0, 0.0)] {
                let made = turned_corner(angle, turned, thickness, 0.0);
                let built = build(&made.document);
                let what = format!("{sides} sides, {thickness} mm, turned {turned}");
                assert_eq!(built.joints.len(), 1, "{what}");
                let joint = &built.joints[0];
                assert_eq!((joint.meeting, joint.kind, joint.problem.as_deref()), (Meeting::Corner, Made::Finger, None), "{what}");
                assert!((joint.angle - angle).abs() < 1e-9 && joint.length == 40.0 && joint.finger_count % 2 == 1, "{what}");
                assert!(joint.edges.iter().all(Option::is_some));
                // The joint's line is the inside corner, which these are built round at the origin.
                assert!(joint.line[0].iter().chain(&joint.line[1][..2]).all(|v| v.abs() < 1e-9) && joint.line[1][2] == 40.0, "{what}");

                // Seen from above, with the corner turned back: wall A lies along
                // x up to the corner, its outside face at y = -t.
                let (sin, cos) = (-turned).to_radians().sin_cos();
                let above = |p: &[f64; 3]| [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos];
                let (s, c) = angle.to_radians().sin_cos();
                // How far a point is outside wall B's inside face, and along B past the corner.
                let off_b = |p: [f64; 2]| p[0] * s + p[1] * c;
                let (a, b) = (in_space(&made, &built, &format!("{}° wall A", (angle * 10.0).round() / 10.0)), in_space(&made, &built, &format!("{}° wall B", (angle * 10.0).round() / 10.0)));
                // Nothing stands proud: no part of A passes B's outside face, nor of B passes A's.
                // (A's outline is on its inside face; its outside face is t further out.)
                for p in a.iter().map(above) {
                    assert!(off_b(p) <= thickness + 1e-9 && off_b([p[0], p[1] - thickness]) <= thickness + 1e-9, "{what}: A stands {} proud of B", off_b(p) - thickness);
                }
                for p in b.iter().map(above) {
                    let far = [p[0] + s * thickness, p[1] + c * thickness];
                    assert!(p[1] >= -thickness - 1e-9 && far[1] >= -thickness - 1e-9, "{what}: B stands {} proud of A", -thickness - p[1].min(far[1]));
                }
                // The fingers come right to the outside: at a square corner or a
                // wider one, A's reach the outside corner itself; at a sharper one
                // their inside edge reaches B's outside face.
                let furthest = a.iter().map(above).map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
                let expected = if angle >= 90.0 - 1e-9 { thickness * (1.0 + c) / s } else { thickness / s };
                assert!((furthest - expected).abs() < 1e-9, "{what}: A's fingers reach {furthest}, not {expected}");
                // And the two never fill the same space.
                let size = 4.0 * thickness;
                let (mut x, mut both, mut some) = (-size, 0, 0);
                while x < size {
                    let mut y = -size;
                    while y < size {
                        let mut z = 0.31;
                        while z < 40.0 {
                            let (sin, cos) = turned.to_radians().sin_cos();
                            let (_, jointed) = made.filled(&built, [x * cos - y * sin, x * sin + y * cos, z]);
                            both += usize::from(jointed > 1);
                            some += usize::from(jointed == 1);
                            z += 0.97;
                        }
                        y += thickness * 0.173;
                    }
                    x += thickness * 0.171;
                }
                assert!(some > 1000 && both == 0, "{what}: {both} points filled twice");
            }
        }
    }

    #[test]
    fn at_a_wide_corner_one_wall_or_the_other_fills_the_outside_corner_all_the_way_up() {
        for angle in [90.0, 108.0, 120.0, 135.0, 150.0] {
            let t = 3.0;
            let made = turned_corner(angle, 0.0, t, 0.0);
            let built = build(&made.document);
            let (s, c) = angle.to_radians().sin_cos();
            // The outside corner, and a point a hair inside it toward the inside corner.
            let outside = [t * (1.0 + c) / s, -t];
            let just_inside = [outside[0] * 0.98, outside[1] * 0.98];
            let count = built.joints[0].finger_count;
            let height = 40.0 / f64::from(count);
            for place in 0..count {
                let z = height * (f64::from(place) + 0.5);
                assert_eq!(made.filled(&built, [just_inside[0], just_inside[1], z]).1, 1, "{angle}°, finger {place}");
            }
            assert_eq!(built.joints[0].names[0], format!("{angle}° wall A"));
        }
    }

    #[test]
    fn a_square_corner_between_turned_walls_is_cut_like_any_finger_joint() {
        let finger = |turned: f64| {
            let made = turned_corner(90.0, turned, 3.0, 0.0);
            let built = build(&made.document);
            assert_eq!(built.joints[0].angle, 90.0);
            [0, 1].map(|k| built.outline(made.document.panels[k].id).unwrap().as_ref().unwrap().outer.clone())
        };
        // Wall A, 50 × 40 with fingers in the two places that miss both ends,
        // each 3 mm long; wall B has the other three. Nothing is cut back.
        let squared = finger(0.0);
        assert_eq!(squared[0], [[0.0, 0.0], [50.0, 0.0], [50.0, 8.0], [53.0, 8.0], [53.0, 16.0], [50.0, 16.0], [50.0, 24.0], [53.0, 24.0], [53.0, 32.0], [50.0, 32.0], [50.0, 40.0], [0.0, 40.0]]);
        assert_eq!(squared[1].iter().map(|p| p[0]).fold(f64::INFINITY, f64::min), -3.0);
        // Turned on the ground, the same parts come out, to the last digit that turning leaves.
        for turned in [30.0, 45.0, 123.0] {
            for (a, b) in finger(turned).iter().flatten().zip(squared.iter().flatten()) {
                assert!((a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9, "turned {turned}: {a:?} against {b:?}");
            }
        }
    }

    #[test]
    fn a_turned_corner_takes_the_users_choice_of_joint_fingers_and_fit() {
        use crate::model::{Joint, JointEnd};
        let outline_of = |made: &Handmade, k: usize| build(&made.document).outline(made.document.panels[k].id).unwrap().as_ref().unwrap().outer.clone();
        let chosen = |first: usize, kind: JointKind, count: Option<u32>, fit: Fit, clearance: f64| {
            let mut made = turned_corner(120.0, 0.0, 3.0, clearance);
            let (a, b) = (made.document.panels[first].id, made.document.panels[1 - first].id);
            let id = crate::id::JointId(made.document.allocate_id());
            made.document.joints.push(Joint { id, a: JointEnd { panel: a, edge: None }, b: JointEnd { panel: b, edge: None }, kind, finger_width: None, finger_count: count, fit });
            made.document.validate().unwrap();
            made
        };
        // A butt joint leaves both walls as drawn.
        let made = chosen(0, JointKind::Butt, None, Fit::Snug, 0.0);
        let built = build(&made.document);
        assert_eq!((built.joints[0].kind, built.joints[0].chosen, built.joints[0].problem.as_deref()), (Made::Butt, true, None));
        assert_eq!(outline_of(&made, 0).len(), 4);
        // A count is kept, and naming wall B first gives it the fingers that miss both ends.
        let made = chosen(1, JointKind::Finger, Some(7), Fit::Snug, 0.0);
        let built = build(&made.document);
        assert_eq!((built.joints[0].finger_count, built.joints[0].names[0].as_str()), (7, "120° wall B"));
        // Wall A now has a finger at each end, so its end is not cut back there.
        let a = outline_of(&made, 0);
        let reach = 3.0 * 30f64.to_radians().tan();
        assert!(a.iter().any(|p| (p[0] - 50.0 - reach).abs() < 1e-9 && p[1] == 0.0) && a.iter().any(|p| (p[0] - 50.0 - reach).abs() < 1e-9 && p[1] == 40.0));
        // With 0.2 mm of clearance each finger is 0.1 mm narrower than its place
        // and each gap 0.1 mm wider, a quarter of the clearance at each side.
        let made = chosen(0, JointKind::Finger, Some(5), Fit::Snug, 0.2);
        let a = outline_of(&made, 0);
        let tips: Vec<f64> = a.iter().filter(|p| (p[0] - 50.0 - reach).abs() < 1e-9).map(|p| p[1]).collect();
        assert_eq!(tips.len(), 4);
        assert!(tips.iter().zip([8.05, 15.95, 24.05, 31.95]).all(|(got, want)| (got - want).abs() < 1e-12), "{tips:?}");
        // A loose fit is the material's loose clearance: wider gaps again.
        let made = chosen(0, JointKind::Finger, Some(5), Fit::Loose, 0.2);
        let loose: Vec<f64> = outline_of(&made, 0).iter().filter(|p| (p[0] - 50.0 - reach).abs() < 1e-9).map(|p| p[1]).collect();
        assert!((loose[0] - 8.0625).abs() < 1e-12, "{loose:?}");
    }

    #[test]
    fn a_wall_cut_back_at_a_corner_has_no_spike_left_where_its_corner_was() {
        // Wall A at a six-sided box's corner is cut back at the bottom and top of
        // its end. Its bottom edge must stop where the cut starts, not run on to
        // the old corner and back.
        let made = turned_corner(120.0, 0.0, 3.0, 0.0);
        let built = build(&made.document);
        let a = &built.outline(made.document.panels[0].id).unwrap().as_ref().unwrap().outer;
        let back = 50.0 - 3.0 * 30f64.to_radians().tan() / 2.0;
        assert!((a[1][0] - back).abs() < 1e-12 && a[1][1] == 0.0, "{a:?}");
        assert!(!a.contains(&[50.0, 0.0]) && !a.contains(&[50.0, 40.0]), "{a:?}");
        // No point repeats and the outline never doubles back on itself.
        for i in 0..a.len() {
            let (p, q, r) = (a[i], a[(i + 1) % a.len()], a[(i + 2) % a.len()]);
            let (u, v) = ([q[0] - p[0], q[1] - p[1]], [r[0] - q[0], r[1] - q[1]]);
            assert!(u[0].hypot(u[1]) > 1e-9, "a point repeats at {q:?}");
            assert!((u[0] * v[1] - u[1] * v[0]).abs() > 1e-9 || u[0] * v[0] + u[1] * v[1] > 0.0, "the outline doubles back at {q:?}");
        }
        // It still encloses what it should: the wall, less what was cut back, plus two fingers.
        let (tip, cut) = (3.0 * 30f64.to_radians().tan(), 3.0 * 30f64.to_radians().tan() / 2.0);
        assert!((crate::outline::signed_area(a) - (50.0 * 40.0 + 2.0 * 8.0 * tip - 3.0 * 8.0 * cut)).abs() < 1e-9);
    }

    #[test]
    fn walls_of_different_heights_are_jointed_only_as_high_as_both_reach() {
        let mut made = turned_corner(120.0, 0.0, 3.0, 0.0);
        // Lower wall B to 25 mm.
        let sketch = made.document.panels[1].sketch;
        for entity in &mut made.document.sketches.iter_mut().find(|s| s.id == sketch).unwrap().entities {
            if let Shape::Line { from, to } = &mut entity.shape {
                for p in [from, to] {
                    if p[1] == 40.0 {
                        p[1] = 25.0;
                    }
                }
            }
        }
        let built = build(&made.document);
        assert_eq!((built.joints[0].length, built.joints[0].kind, built.joints[0].finger_count), (25.0, Made::Finger, 3));
        // Above the joint the taller wall's end is as drawn.
        let a = &built.outline(made.document.panels[0].id).unwrap().as_ref().unwrap().outer;
        assert!(a.contains(&[50.0, 40.0]) && a.contains(&[50.0, 25.0]), "{a:?}");
    }
}
