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
use crate::model::{Document, FEWEST_FINGERS, JointKind, ThicknessSide};
use crate::outline::{Outline, outline};
use crate::rect::{Rect, Side, rect_of, side_of};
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
    /// How many fingers there are, counting both panels', and how wide each is.
    pub finger_count: u32,
    pub finger_width: f64,
    /// The finger width and count the user asked for, where they asked.
    pub asked_width: Option<f64>,
    pub asked_count: Option<u32>,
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
        self.outlines
            .iter()
            .find(|(id, _)| *id == panel)
            .map(|(_, o)| o)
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
    slab(document, panel).map(|s| Solid {
        lo: s.lo,
        hi: s.hi,
        normal: s.normal,
        thickness: s.thickness,
    })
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

/// A rectangular panel squared up with the world's axes: the space it fills
/// and how its own x and y run.
struct Slab {
    id: PanelId,
    name: String,
    rect: Rect,
    thickness: f64,
    clearance: f64,
    lo: [f64; 3],
    hi: [f64; 3],
    /// The world axis its thickness runs along.
    normal: usize,
    /// The world axis, and the direction along it, of its own x and of its own y.
    axes: [(usize, f64); 2],
    origin: [f64; 3],
    /// Its four sides' edges.
    edges: Vec<(Side, EntityId)>,
    /// What its joints cut into each side.
    features: Vec<Feature>,
    /// The slots its joints cut through its face, in its own x and y.
    slots: Vec<Rect>,
}

impl Slab {
    /// A panel narrower than twice its thickness cannot hold a tab one
    /// thickness deep and have anything left, so it is not jointed.
    fn too_narrow(&self) -> bool {
        self.rect.width().min(self.rect.length()) < 2.0 * self.thickness - TOLERANCE
    }
}

impl Slab {
    /// Whether a tab would stand in, or within a thickness of, a slot already
    /// cut into the same side.
    fn slotted_near(&self, tab: &Feature) -> bool {
        let margin = self.thickness;
        self.features.iter().any(|f| {
            f.side == tab.side
                && f.out < 0.0
                && f.from - margin < tab.to
                && tab.from < f.to + margin
        })
    }
}

/// A tab standing out from one side of a panel, or a notch cut into it.
#[derive(Debug, Clone, Copy)]
struct Feature {
    side: Side,
    /// Where it starts and ends along the side, in the panel's own x or y.
    from: f64,
    to: f64,
    /// How far it stands out. A notch goes the other way and is negative.
    out: f64,
}

/// Work out every joint in a document and the outlines they leave.
pub fn build(document: &Document) -> Built {
    let mut slabs: Vec<Option<Slab>> = document
        .panels
        .iter()
        .map(|p| slab(document, p.id))
        .collect();
    let mut joints = Vec::new();
    let mut too_narrow: Vec<String> = Vec::new();

    // Panels that cross are slotted first, so that tabs can keep clear of the slots.
    for i in 0..slabs.len() {
        for j in i + 1..slabs.len() {
            let (Some(a), Some(b)) = (&slabs[i], &slabs[j]) else {
                continue;
            };
            let Some(crossing) = cross(a, b) else {
                continue;
            };
            // The user's choice names the panel slotted from above first;
            // otherwise the earlier panel is, and the later one drops onto it.
            let chosen = document.joint_between(a.id, b.id);
            let (upper, lower) = if chosen.is_some_and(|c| c.a.panel == b.id) {
                (j, i)
            } else {
                (i, j)
            };
            let (above, below) = (
                slabs[upper].as_ref().expect("checked"),
                slabs[lower].as_ref().expect("checked"),
            );
            let slots = [
                half_slot(above, below, &crossing, true),
                half_slot(below, above, &crossing, false),
            ];
            let mut view = JointView {
                panels: [above.id, below.id],
                names: [above.name.clone(), below.name.clone()],
                edges: [edge_on(above, slots[0].side), edge_on(below, slots[1].side)],
                meeting: Meeting::Cross,
                kind: Made::Butt,
                chosen: chosen.is_some(),
                line: crossing.line,
                length: crossing.to - crossing.from,
                finger_count: 0,
                finger_width: 0.0,
                asked_width: None,
                asked_count: None,
                problem: None,
            };
            if clashes(above, &slots[..1]) || clashes(below, &slots[1..]) {
                view.problem = Some("Another joint already uses part of that edge".into());
            } else {
                view.kind = Made::HalfLap;
                slabs[upper]
                    .as_mut()
                    .expect("checked")
                    .features
                    .push(slots[0]);
                slabs[lower]
                    .as_mut()
                    .expect("checked")
                    .features
                    .push(slots[1]);
            }
            joints.push(view);
        }
    }

    for i in 0..slabs.len() {
        for j in i + 1..slabs.len() {
            let (Some(a), Some(b)) = (&slabs[i], &slabs[j]) else {
                continue;
            };
            // Whichever of the two ends against the other.
            let found = meet(a, b)
                .map(|m| (i, j, m))
                .or_else(|| meet(b, a).map(|m| (j, i, m)));
            let Some((p, q, met)) = found else { continue };
            let (ending, carrying) = (
                slabs[p].as_ref().expect("checked"),
                slabs[q].as_ref().expect("checked"),
            );
            let chosen = document.joint_between(ending.id, carrying.id);
            let wanted = chosen.map_or(JointKind::Finger, |j| j.kind);
            let mut view = JointView {
                panels: [ending.id, carrying.id],
                names: [ending.name.clone(), carrying.name.clone()],
                edges: [
                    edge_on(ending, met.ending_side),
                    met.carrying_side.and_then(|s| edge_on(carrying, s)),
                ],
                meeting: met.meeting,
                kind: Made::Butt,
                chosen: chosen.is_some(),
                line: met.line,
                length: met.to - met.from,
                finger_count: 0,
                finger_width: 0.0,
                asked_width: chosen.and_then(|j| j.finger_width),
                asked_count: chosen.and_then(|j| j.finger_count),
                problem: None,
            };
            if wanted == JointKind::Finger {
                let thickest = ending.thickness.max(carrying.thickness);
                let count = match [ending, carrying].into_iter().find(|s| s.too_narrow()) {
                    Some(narrow) => {
                        if !too_narrow.contains(&narrow.name) {
                            too_narrow.push(narrow.name.clone());
                        }
                        Err(format!(
                            "{} is too narrow to joint: {NARROW_RULE}",
                            narrow.name
                        ))
                    }
                    None => fingers(view.length, thickest, view.asked_width, view.asked_count),
                };
                match count {
                    Ok(count) => {
                        let (mut tabs, mut notches, mut slots) = cut(ending, carrying, &met, count);
                        // A tab that would stand where a half-lap slot opens is left out,
                        // along with whatever was to receive it.
                        let in_a_slot: Vec<bool> =
                            tabs.iter().map(|tab| ending.slotted_near(tab)).collect();
                        let mut keep = in_a_slot.iter().map(|gone| !gone);
                        tabs.retain(|_| keep.next().unwrap_or(true));
                        let mut keep = in_a_slot.iter().map(|gone| !gone);
                        notches.retain(|_| keep.next().unwrap_or(true));
                        let mut keep = in_a_slot.iter().map(|gone| !gone);
                        slots.retain(|_| keep.next().unwrap_or(true));
                        if tabs.is_empty() {
                            view.problem = Some(
                                "Half-lap slots leave no room for tabs along this edge".into(),
                            );
                        } else if clashes(ending, &tabs) || clashes(carrying, &notches) {
                            view.problem =
                                Some("Another joint already uses part of this edge".into());
                        } else if slots.iter().any(|slot| too_near_an_edge(carrying, slot)) {
                            view.problem = Some(format!(
                                "It is too close to the edge of {} to cut slots",
                                carrying.name
                            ));
                        } else if slots
                            .iter()
                            .any(|slot| carrying.slots.iter().any(|old| overlap(slot, old)))
                        {
                            view.problem = Some(format!(
                                "Another joint already has slots there in {}",
                                carrying.name
                            ));
                        } else {
                            view.kind = if met.meeting == Meeting::Corner {
                                Made::Finger
                            } else {
                                Made::TabSlot
                            };
                            view.finger_count = count;
                            view.finger_width = view.length / f64::from(count);
                            slabs[p].as_mut().expect("checked").features.extend(tabs);
                            let carrying = slabs[q].as_mut().expect("checked");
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

    let outlines = document
        .panels
        .iter()
        .zip(&slabs)
        .map(|(panel, slab)| {
            let built = match slab {
                Some(slab) => {
                    // A hole runs clockwise.
                    let hole =
                        |r: &Rect| vec![r.min, [r.min[0], r.max[1]], r.max, [r.max[0], r.min[1]]];
                    Ok(Outline {
                        outer: shaped(&slab.rect, &slab.features),
                        holes: slab.slots.iter().map(hole).collect(),
                    })
                }
                // A panel that is not a squared-up rectangle is left as drawn.
                None => match document.sketch(panel.sketch) {
                    Some(sketch) => outline(sketch).map_err(|e| e.to_string()),
                    None => Err("its outline is missing".to_owned()),
                },
            };
            (panel.id, built)
        })
        .collect();
    Built {
        outlines,
        joints,
        too_narrow,
    }
}

/// How many fingers a joint `length` long gets, counting both panels'. An
/// asked-for count is used as given; otherwise the count that brings each
/// finger nearest the asked-for width, or three thicknesses.
pub fn fingers(
    length: f64,
    thickness: f64,
    width: Option<f64>,
    count: Option<u32>,
) -> Result<u32, String> {
    let fewest = f64::from(FEWEST_FINGERS);
    if length < fewest * thickness - TOLERANCE {
        return Err("This edge is too short for fingers as wide as the material is thick".into());
    }
    if let Some(count) = count {
        if length / f64::from(count) < thickness - TOLERANCE {
            return Err(
                "That many fingers would each be narrower than the material is thick".into(),
            );
        }
        return Ok(count);
    }
    let aim = width
        .unwrap_or(FINGER_WIDTH_IN_THICKNESSES * thickness)
        .max(thickness);
    // The odd counts either side of the ideal; take the one whose fingers are nearer the aim.
    let ideal = (length / aim).max(fewest);
    let below = ((ideal.floor() as u32).saturating_sub(1) | 1).max(FEWEST_FINGERS);
    let above = below + 2;
    let off = |n: u32| (length / f64::from(n) - aim).abs();
    let mut count = if off(above) < off(below) {
        above
    } else {
        below
    };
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
    /// The side of the ending panel that touches the other panel's face.
    ending_side: Side,
    /// At a corner, the side of the carrying panel the ending panel is flush with.
    carrying_side: Option<Side>,
    line: [[f64; 3]; 2],
}

/// Where two panels cross: each carries on through the other.
struct Crossing {
    /// The world axis the crossing runs along, and where it starts and ends on it.
    along: usize,
    from: f64,
    to: f64,
    line: [[f64; 3]; 2],
}

/// Whether two panels pass right through each other, and where.
fn cross(p: &Slab, q: &Slab) -> Option<Crossing> {
    if p.normal == q.normal {
        return None;
    }
    let (kp, kq) = (p.normal, q.normal);
    let along = 3 - kp - kq;
    // Each one's thickness lies inside the other, clear of its ends.
    let inside = |k: usize, thin: &Slab, wide: &Slab| {
        thin.lo[k] > wide.lo[k] + TOLERANCE && thin.hi[k] < wide.hi[k] - TOLERANCE
    };
    if !inside(kp, p, q) || !inside(kq, q, p) {
        return None;
    }
    let (from, to) = (p.lo[along].max(q.lo[along]), p.hi[along].min(q.hi[along]));
    if to - from <= TOLERANCE {
        return None;
    }
    let mut start = [0.0; 3];
    start[kp] = (p.lo[kp] + p.hi[kp]) / 2.0;
    start[kq] = (q.lo[kq] + q.hi[kq]) / 2.0;
    let mut end = start;
    start[along] = from;
    end[along] = to;
    Some(Crossing {
        along,
        from,
        to,
        line: [start, end],
    })
}

/// The slot a half-lap cuts into `panel` to let `other` through: from the
/// panel's high edge down to the middle of the crossing, or from its low edge
/// up to it. It is as wide as the other panel is thick, plus the clearance.
fn half_slot(panel: &Slab, other: &Slab, crossing: &Crossing, from_above: bool) -> Feature {
    let middle = (crossing.from + crossing.to) / 2.0;
    let ease = panel.clearance / 2.0;
    let k = other.normal;
    let (from, to) = own_range(panel, k, other.lo[k] - ease, other.hi[k] + ease);
    let depth = if from_above {
        panel.hi[crossing.along] - middle
    } else {
        middle - panel.lo[crossing.along]
    };
    Feature {
        side: side_facing(panel, crossing.along, from_above),
        from,
        to,
        out: -depth,
    }
}

/// Whether `p`'s edge ends against `q`'s face, and where.
fn meet(p: &Slab, q: &Slab) -> Option<Met> {
    if p.normal == q.normal {
        return None;
    }
    let (kp, kq) = (p.normal, q.normal);
    let along = 3 - kp - kq;
    let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
    // p stops at one of q's faces.
    let above = near(p.lo[kq], q.hi[kq]);
    let below = near(p.hi[kq], q.lo[kq]);
    if !(above || below) {
        return None;
    }
    // All of p's thickness lands on q.
    if p.lo[kp] < q.lo[kp] - TOLERANCE || p.hi[kp] > q.hi[kp] + TOLERANCE {
        return None;
    }
    let (from, to) = (p.lo[along].max(q.lo[along]), p.hi[along].min(q.hi[along]));
    if to - from <= TOLERANCE {
        return None;
    }
    let (flush_low, flush_high) = (near(p.lo[kp], q.lo[kp]), near(p.hi[kp], q.hi[kp]));
    let meeting = if flush_low || flush_high {
        Meeting::Corner
    } else {
        Meeting::Tee
    };
    let ending_side = side_facing(p, kq, below);
    let carrying_side = (meeting == Meeting::Corner).then(|| side_facing(q, kp, flush_high));

    let mut start = [0.0; 3];
    start[kq] = (q.lo[kq] + q.hi[kq]) / 2.0;
    start[kp] = (p.lo[kp] + p.hi[kp]) / 2.0;
    let mut end = start;
    start[along] = from;
    end[along] = to;
    Some(Met {
        meeting,
        along,
        from,
        to,
        ending_side,
        carrying_side,
        line: [start, end],
    })
}

/// The side of a panel that faces along a world axis, toward its high end or its low end.
fn side_facing(slab: &Slab, axis: usize, high: bool) -> Side {
    let own = if slab.axes[0].0 == axis { 0 } else { 1 };
    let toward_max = high == (slab.axes[own].1 > 0.0);
    match (own, toward_max) {
        (0, true) => Side::MaxX,
        (0, false) => Side::MinX,
        (_, true) => Side::MaxY,
        (_, false) => Side::MinY,
    }
}

fn edge_on(slab: &Slab, side: Side) -> Option<EntityId> {
    slab.edges
        .iter()
        .find(|(s, _)| *s == side)
        .map(|(_, id)| *id)
}

/// A stretch of a world axis, in a panel's own x or y, lowest first.
fn own_range(slab: &Slab, axis: usize, from: f64, to: f64) -> (f64, f64) {
    let (_, direction) = slab
        .axes
        .iter()
        .find(|(a, _)| *a == axis)
        .expect("the joint runs along one of the panel's axes");
    let own = |world: f64| direction * (world - slab.origin[axis]);
    let (a, b) = (own(from), own(to));
    (a.min(b), a.max(b))
}

/// What a joint cuts: the tabs it adds to the ending panel, and what it takes
/// from the carrying one to receive them. At a corner that is notches in the
/// carrying panel's edge; at a tee it is slots through its face. Tabs are
/// counted along the joint from one end and the ending panel has every second
/// one, so the carrying panel keeps both ends.
fn cut(
    ending: &Slab,
    carrying: &Slab,
    met: &Met,
    count: u32,
) -> (Vec<Feature>, Vec<Feature>, Vec<Rect>) {
    let width = (met.to - met.from) / f64::from(count);
    let ease = carrying.clearance / 2.0;
    let mut tabs = Vec::new();
    let mut notches = Vec::new();
    let mut slots = Vec::new();
    for i in (1..count).step_by(2) {
        let (from, to) = (
            met.from + width * f64::from(i),
            met.from + width * f64::from(i + 1),
        );
        let (a, b) = own_range(ending, met.along, from, to);
        tabs.push(Feature {
            side: met.ending_side,
            from: a,
            to: b,
            out: carrying.thickness,
        });
        // What receives the tab is wider than it by the carrying panel's clearance.
        let (a, b) = own_range(carrying, met.along, from - ease, to + ease);
        match met.carrying_side {
            // A notch as deep as the ending panel is thick.
            Some(side) => notches.push(Feature {
                side,
                from: a,
                to: b,
                out: -ending.thickness,
            }),
            // A slot as wide as the ending panel is thick, with the same clearance.
            None => {
                let across = ending.normal;
                let (c, d) = own_range(
                    carrying,
                    across,
                    ending.lo[across] - ease,
                    ending.hi[across] + ease,
                );
                let along_is_x = carrying.axes[0].0 == met.along;
                slots.push(if along_is_x {
                    Rect {
                        min: [a, c],
                        max: [b, d],
                    }
                } else {
                    Rect {
                        min: [c, a],
                        max: [d, b],
                    }
                });
            }
        }
    }
    (tabs, notches, slots)
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    (0..2).all(|k| a.min[k] < b.max[k] + TOLERANCE && b.min[k] < a.max[k] + TOLERANCE)
}

/// Whether a slot would leave less than one thickness of material between
/// itself and the panel's edge.
fn too_near_an_edge(slab: &Slab, slot: &Rect) -> bool {
    let margin = slab.thickness - TOLERANCE;
    (0..2)
        .any(|k| slot.min[k] - slab.rect.min[k] < margin || slab.rect.max[k] - slot.max[k] < margin)
}

/// Whether any of these features would overlap one already on the panel, or
/// run off the end of its side.
fn clashes(slab: &Slab, new: &[Feature]) -> bool {
    new.iter().any(|f| {
        let (low, high) = match f.side {
            Side::MinY | Side::MaxY => (slab.rect.min[0], slab.rect.max[0]),
            Side::MinX | Side::MaxX => (slab.rect.min[1], slab.rect.max[1]),
        };
        f.from <= low + TOLERANCE
            || f.to >= high - TOLERANCE
            || slab.features.iter().any(|old| {
                old.side == f.side && old.from < f.to + TOLERANCE && f.from < old.to + TOLERANCE
            })
    })
}

/// Turns a place along one side of a rectangle, and a distance out from that
/// side, into a point.
type OnSide = fn(&Rect, f64, f64) -> [f64; 2];

/// A rectangle's outline, counter-clockwise from its lowest corner, with tabs
/// and notches along its sides.
fn shaped(rect: &Rect, features: &[Feature]) -> Vec<[f64; 2]> {
    let ([x0, y0], [x1, y1]) = (rect.min, rect.max);
    let mut points = Vec::with_capacity(4 + 4 * features.len());
    // Each side in turn: where it starts, and how a place along it and a
    // distance out from it become a point.
    let sides: [(Side, [f64; 2], OnSide, bool); 4] = [
        (Side::MinY, [x0, y0], |r, s, out| [s, r.min[1] - out], true),
        (Side::MaxX, [x1, y0], |r, s, out| [r.max[0] + out, s], true),
        (Side::MaxY, [x1, y1], |r, s, out| [s, r.max[1] + out], false),
        (Side::MinX, [x0, y1], |r, s, out| [r.min[0] - out, s], false),
    ];
    for (side, corner, at, rising) in sides {
        points.push(corner);
        let mut on_side: Vec<&Feature> = features.iter().filter(|f| f.side == side).collect();
        on_side.sort_by(|a, b| a.from.total_cmp(&b.from));
        if !rising {
            on_side.reverse();
        }
        for f in on_side {
            let (first, last) = if rising {
                (f.from, f.to)
            } else {
                (f.to, f.from)
            };
            points.extend([
                at(rect, first, 0.0),
                at(rect, first, f.out),
                at(rect, last, f.out),
                at(rect, last, 0.0),
            ]);
        }
    }
    points
}

/// A panel as a slab, if it is a rectangle squared up with the world's axes.
fn slab(document: &Document, id: PanelId) -> Option<Slab> {
    let panel = document.panel(id)?;
    let sketch = document.sketch(panel.sketch)?;
    let material = document.material(panel.material)?;
    let rect = rect_of(sketch)?;
    let plane = sketch.plane;
    let axis_of = |v: [f64; 3]| {
        let k = (0..3).find(|&k| (v[k].abs() - 1.0).abs() <= TOLERANCE)?;
        (0..3)
            .all(|i| i == k || v[i].abs() <= TOLERANCE)
            .then_some((k, v[k].signum()))
    };
    let (x, y, n) = (
        axis_of(plane.x_axis)?,
        axis_of(plane.y_axis)?,
        axis_of(plane.normal())?,
    );
    let depth = match panel.thickness_side {
        ThicknessSide::Positive => material.thickness,
        ThicknessSide::Negative => -material.thickness,
    };
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for (px, py, pz) in [
        (rect.min[0], rect.min[1], 0.0),
        (rect.max[0], rect.max[1], depth),
    ] {
        let mut point = plane.origin;
        point[x.0] += x.1 * px;
        point[y.0] += y.1 * py;
        point[n.0] += n.1 * pz;
        for k in 0..3 {
            lo[k] = lo[k].min(point[k]);
            hi[k] = hi[k].max(point[k]);
        }
    }
    let edges = sketch
        .entities
        .iter()
        .filter_map(|e| Some((side_of(sketch, e.id)?, e.id)))
        .collect();
    Some(Slab {
        id,
        name: panel.name.clone(),
        rect,
        thickness: material.thickness,
        clearance: material.joint_clearance,
        lo,
        hi,
        normal: n.0,
        axes: [x, y],
        origin: plane.origin,
        edges,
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
        design
            .add_box(BoxShape {
                a: [0.0, 0.0],
                b: [w, l],
                height: h,
                floor,
                raised: 0.0,
            })
            .unwrap();
        design.end_stroke();
        design
    }

    /// Whether a point is inside a polygon. Points are never tested on an edge.
    fn inside(polygon: &[[f64; 2]], p: [f64; 2]) -> bool {
        let mut within = false;
        for i in 0..polygon.len() {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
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
                depth > 0.0
                    && depth < t
                    && inside(&outline.outer, at)
                    && !outline.holes.iter().any(|hole| inside(hole, at))
            })
            .count()
    }

    #[test]
    fn a_jointed_box_fills_its_shell_exactly_once_everywhere() {
        // Sample the whole box on a fine grid that never lands on a face. In
        // the shell there must be exactly one panel; in the hollow, none. This
        // covers every finger and the corners where three panels meet.
        for floor in [FloorFit::Under, FloorFit::Inside] {
            for (w, l, h, t) in [
                (60.0, 44.0, 30.0, 3.0),
                (40.0, 52.0, 26.0, 6.0),
                (31.0, 29.5, 17.0, 1.5),
                (90.0, 40.0, 40.0, 4.3),
            ] {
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
        assert!(built.joints.iter().all(|j| j.meeting == Meeting::Corner
            && j.kind == Made::Finger
            && !j.chosen
            && j.problem.is_none()));
        let between = |p: &str, q: &str| {
            built
                .joints
                .iter()
                .find(|j| j.names == [p, q])
                .unwrap_or_else(|| panic!("no joint {p} / {q}"))
        };
        // The side walls end against the front and back walls; every wall ends on the floor.
        let corner = between("Left wall", "Front wall");
        assert_eq!((corner.length, corner.finger_count), (77.0, 9));
        assert!((corner.finger_width - 77.0 / 9.0).abs() < 1e-12);
        assert_eq!(corner.line, [[1.5, 1.5, 3.0], [1.5, 1.5, 80.0]]);
        let foot = between("Front wall", "Floor");
        assert_eq!((foot.length, foot.finger_count), (200.0, 23));
        assert_eq!(between("Right wall", "Floor").length, 114.0);
        // Each joint names the edge of each panel that lies along it.
        assert!(
            built
                .joints
                .iter()
                .all(|j| j.edges.iter().all(Option::is_some))
        );
    }

    #[test]
    fn fingers_are_odd_in_number_near_three_thicknesses_wide_and_never_thinner_than_the_material() {
        for thickness in [1.5, 3.0, 4.3, 6.0, 12.0] {
            let mut length = 3.0 * thickness;
            while length < 900.0 {
                let count = fingers(length, thickness, None, None).unwrap();
                let width = length / f64::from(count);
                assert!(
                    count >= 3 && count % 2 == 1,
                    "{length} in {thickness}: {count}"
                );
                assert!(
                    width >= thickness - 1e-9,
                    "{length} in {thickness}: fingers {width} wide"
                );
                if length >= 15.0 * thickness {
                    assert!(
                        (width / thickness - 3.0).abs() < 0.7,
                        "{length} in {thickness}: fingers {width} wide"
                    );
                }
                length += 3.7;
            }
        }
        assert_eq!(fingers(90.0, 3.0, None, None), Ok(11));
        assert_eq!(fingers(90.0, 3.0, Some(15.0), None), Ok(7));
        assert_eq!(
            fingers(90.0, 3.0, Some(0.5), None),
            Ok(29),
            "an aim narrower than the material is held to its thickness"
        );
        assert_eq!(fingers(90.0, 3.0, Some(500.0), None), Ok(3));
        assert_eq!(
            fingers(90.0, 3.0, Some(15.0), Some(11)),
            Ok(11),
            "a count wins over a width"
        );
        assert!(
            fingers(8.9, 3.0, None, None)
                .unwrap_err()
                .contains("too short")
        );
        assert!(
            fingers(90.0, 3.0, None, Some(31))
                .unwrap_err()
                .contains("narrower than the material")
        );
    }

    #[test]
    fn the_panel_that_carries_on_keeps_the_corners_and_tabs_are_one_thickness_long() {
        let design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let built = build(design.document());
        let outline = |name: &str| {
            let panel = design
                .document()
                .panels
                .iter()
                .find(|p| p.name == name)
                .unwrap();
            built.outline(panel.id).unwrap().clone().unwrap().outer
        };
        let reach = |points: &[[f64; 2]]| {
            let low = [0, 1].map(|k| points.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min));
            let high = [0, 1].map(|k| {
                points
                    .iter()
                    .map(|p| p[k])
                    .fold(f64::NEG_INFINITY, f64::max)
            });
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
        let total: f64 = [
            "Floor",
            "Front wall",
            "Back wall",
            "Left wall",
            "Right wall",
        ]
        .iter()
        .map(|n| signed_area(&outline(n)) * 3.0)
        .sum();
        let shell = 200.0 * 120.0 * 80.0 - 194.0 * 114.0 * 77.0;
        assert!((total - shell).abs() < 1e-6, "{total} vs {shell}");
        // Every outline is a simple counter-clockwise loop of square corners.
        for name in ["Floor", "Front wall", "Left wall"] {
            let points = outline(name);
            assert!(signed_area(&points) > 0.0);
            for i in 0..points.len() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                assert!(
                    (a[0] == b[0]) != (a[1] == b[1]),
                    "{name}: an edge that is not square, or has no length"
                );
            }
        }
    }

    #[test]
    fn clearance_widens_the_notches_and_leaves_the_tabs_alone() {
        let mut design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let area = |design: &History, name: &str| {
            let built = build(design.document());
            let panel = design
                .document()
                .panels
                .iter()
                .find(|p| p.name == name)
                .unwrap();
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
        assert_eq!(
            design
                .set_material_clearance(material, 1.5)
                .unwrap_err()
                .to_string(),
            "Joint clearance must be between -1 and 1 mm"
        );
        assert!(design.set_material_clearance(material, f64::NAN).is_err());
        design.set_material_clearance(material, -0.05).unwrap();
        assert!(area(&design, "Floor") > floor);
    }

    #[test]
    fn a_joint_can_be_set_to_butt_or_given_a_finger_width_or_count_and_undone() {
        let mut design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        let (floor, front, back, left, right) = (ids[0], ids[1], ids[2], ids[3], ids[4]);
        let joint = |design: &History, p: PanelId, q: PanelId| {
            build(design.document())
                .joints
                .into_iter()
                .find(|j| j.panels == [p, q])
                .unwrap()
        };
        let plain = build(design.document());

        // Either order of the two panels names the joint.
        design
            .set_joint(front, left, JointKind::Butt, None, None)
            .unwrap();
        let butt = joint(&design, left, front);
        assert_eq!(
            (butt.kind, butt.chosen, butt.finger_count),
            (Made::Butt, true, 0)
        );
        let record = design.document().joints[0].clone();
        assert_eq!((record.a.panel, record.b.panel), (left, front));
        assert!(record.a.edge.is_some() && record.b.edge.is_some());
        // The other seven joints are untouched.
        assert_eq!(
            build(design.document())
                .joints
                .iter()
                .filter(|j| j.kind == Made::Finger)
                .count(),
            7
        );

        design
            .set_joint(left, front, JointKind::Finger, Some(30.0), None)
            .unwrap();
        assert_eq!(joint(&design, left, front).finger_count, 3);
        design
            .set_joint(left, front, JointKind::Finger, None, Some(5))
            .unwrap();
        assert_eq!(joint(&design, left, front).finger_count, 5);
        assert_eq!(
            design.document().joints.len(),
            1,
            "one record per pair of panels"
        );
        // Asking for the same again is not an edit.
        design
            .set_joint(left, front, JointKind::Finger, None, Some(5))
            .unwrap();
        assert_eq!(
            design
                .undo_labels()
                .filter(|l| *l == "Change joint")
                .count(),
            3
        );

        // Refusals change nothing.
        let before = design.document().clone();
        assert_eq!(
            design
                .set_joint(left, front, JointKind::Finger, None, Some(4))
                .unwrap_err()
                .to_string(),
            "Finger count must be an odd number, 3 or more"
        );
        assert_eq!(
            design
                .set_joint(left, front, JointKind::Finger, Some(0.0), None)
                .unwrap_err()
                .to_string(),
            "Finger width must be greater than zero"
        );
        assert_eq!(
            design
                .set_joint(left, right, JointKind::Butt, None, None)
                .unwrap_err()
                .to_string(),
            "Those two panels do not meet"
        );
        assert_eq!(design.document(), &before);
        let _ = (floor, back);

        // More fingers than fit is shown as a problem, and the joint is made butt.
        design
            .set_joint(left, front, JointKind::Finger, None, Some(51))
            .unwrap();
        let narrow = joint(&design, left, front);
        assert_eq!(narrow.kind, Made::Butt);
        assert!(
            narrow
                .problem
                .as_deref()
                .unwrap()
                .contains("narrower than the material")
        );
        let warnings = crate::flat::flat(design.document()).warnings;
        assert_eq!(
            warnings,
            [
                "Left wall and Front wall are butt-jointed. That many fingers would each be narrower than the material is thick"
            ]
        );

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
        design
            .set_joint(left, front, JointKind::Finger, None, Some(5))
            .unwrap();
        design
            .set_joint(front, floor, JointKind::Butt, None, None)
            .unwrap();

        // Resizing the box keeps both choices.
        let all: [PanelId; 5] = ids.clone().try_into().unwrap();
        design
            .set_box(
                all,
                BoxShape {
                    a: [0.0, 0.0],
                    b: [300.0, 150.0],
                    height: 120.0,
                    floor: FloorFit::Under,
                    raised: 0.0,
                },
                false,
            )
            .unwrap();
        let built = build(design.document());
        let corner = built
            .joints
            .iter()
            .find(|j| j.panels == [left, front])
            .unwrap();
        assert_eq!((corner.finger_count, corner.length), (5, 117.0));
        assert_eq!(
            built
                .joints
                .iter()
                .find(|j| j.panels == [front, floor])
                .unwrap()
                .kind,
            Made::Butt
        );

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
        design
            .add_panel_on(Plane::facing_front(0.0), [0.0, 0.0], [100.0, 40.0])
            .unwrap();
        design.end_stroke();
        let built = build(design.document());
        assert_eq!(built.joints.len(), 1);
        assert_eq!(
            (built.joints[0].names.clone(), built.joints[0].meeting),
            (
                ["Panel 1".to_owned(), "Panel 2".to_owned()],
                Meeting::Corner
            )
        );
        // One standing a millimeter away, and one lying parallel, meet nothing.
        design
            .add_panel_on(Plane::facing_front(-10.0), [0.0, 0.0], [100.0, 40.0])
            .unwrap();
        design.end_stroke();
        design.add_panel([0.0, 200.0], [100.0, 260.0]).unwrap();
        design.end_stroke();
        assert_eq!(build(design.document()).joints.len(), 1);
    }

    /// A 200 × 120 × 80 box with a divider across it, 54 mm high, 60 mm back.
    fn divided(t: f64) -> (History, PanelId) {
        let mut design = boxed(200.0, 120.0, 80.0, t, FloorFit::Under);
        let across = Plane {
            origin: [0.0, 60.0, 0.0],
            ..Plane::facing_front(60.0)
        };
        let divider = design
            .add_panel_on(across, [t, t], [200.0 - t, t + 54.0])
            .unwrap();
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
        let tees: Vec<&JointView> = built
            .joints
            .iter()
            .filter(|j| j.meeting == Meeting::Tee)
            .collect();
        assert_eq!(tees.len(), 3);
        assert!(tees.iter().all(|j| j.panels[0] == divider
            && j.kind == Made::TabSlot
            && j.problem.is_none()
            && j.edges[1].is_none()));
        let foot = tees.iter().find(|j| j.panels[1] == floor).unwrap();
        assert_eq!((foot.length, foot.finger_count), (194.0, 21));

        // The floor gains one slot per tab: 10 of them, each as wide as the divider is thick.
        let floor_outline = built.outline(floor).unwrap().as_ref().unwrap();
        assert_eq!(floor_outline.holes.len(), 10);
        for hole in &floor_outline.holes {
            assert!(signed_area(hole) < 0.0, "a hole runs clockwise");
            let ys: Vec<f64> = hole.iter().map(|p| p[1]).collect();
            assert_eq!(
                (
                    ys.iter().copied().fold(f64::INFINITY, f64::min),
                    ys.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                ),
                (57.0, 60.0)
            );
            assert!((signed_area(hole).abs() - 194.0 / 21.0 * 3.0).abs() < 1e-9);
        }
        // Each side wall gains slots where the divider's ends come through: 54 mm gives 7 fingers, so 3 tabs.
        assert_eq!(
            built.outline(left).unwrap().as_ref().unwrap().holes.len(),
            3
        );
        // The divider grows tabs on three sides and keeps its top edge straight.
        let shape = &built.outline(divider).unwrap().as_ref().unwrap().outer;
        assert_eq!(shape.len(), 4 + 4 * (10 + 3 + 3));
        let reach = |k: usize| {
            (
                shape.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min),
                shape.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max),
            )
        };
        assert_eq!((reach(0), reach(1)), ((0.0, 200.0), (0.0, 57.0)));
    }

    #[test]
    fn a_divided_box_fills_its_space_exactly_once_everywhere() {
        for t in [3.0, 6.0, 1.5] {
            let (design, _) = divided(t);
            let doc = design.document();
            let built = build(doc);
            // Where the panels were drawn, as plain slabs.
            let slabs: Vec<_> = doc
                .panels
                .iter()
                .map(|p| space_of(doc, p.id).unwrap())
                .collect();
            let drawn = |p: [f64; 3]| {
                slabs
                    .iter()
                    .filter(|(lo, hi)| (0..3).all(|k| p[k] > lo[k] && p[k] < hi[k]))
                    .count()
            };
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
                    y += if (y - 58.5).abs() < 6.0 || !(8.0..=112.0).contains(&y) {
                        step
                    } else {
                        7.0 * step
                    };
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
            let span = |k: usize| {
                hole.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max)
                    - hole.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min)
            };
            [span(0), span(1)]
        };
        let tight = slot(&design);
        let material = design.document().materials[0].id;
        design.set_material_clearance(material, 0.1).unwrap();
        let eased = slot(&design);
        assert!(
            (eased[0] - tight[0] - 0.1).abs() < 1e-9 && (eased[1] - tight[1] - 0.1).abs() < 1e-9
        );
        // In the cut file each slot is drawn one kerf smaller, so that it cuts to size.
        let flat = crate::flat::flat(design.document());
        assert!(flat.warnings.is_empty(), "{:?}", flat.warnings);
        let part = flat
            .sheets
            .iter()
            .flat_map(|s| &s.parts)
            .find(|p| p.name == "Floor")
            .unwrap();
        assert_eq!(part.cuts.len(), 11, "ten slots, then the outside");
        let first = &part.cuts[0];
        let across = first.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max)
            - first.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        assert!((across - (3.1 - 0.15)).abs() < 1e-6, "{across}");
    }

    #[test]
    fn a_tee_too_close_to_an_edge_or_set_to_butt_cuts_nothing() {
        let mut design = new_design();
        let floor = design.add_panel([0.0, 0.0], [100.0, 60.0]).unwrap();
        design.end_stroke();
        // Standing on the floor 2 mm in from its front edge: under one thickness.
        let near = Plane {
            origin: [0.0, 5.0, 3.0],
            ..Plane::facing_front(5.0)
        };
        let wall = design
            .add_panel_on(near, [10.0, 0.0], [90.0, 40.0])
            .unwrap();
        design.end_stroke();
        let built = build(design.document());
        assert_eq!(
            (built.joints[0].meeting, built.joints[0].kind),
            (Meeting::Tee, Made::Butt)
        );
        assert_eq!(
            built.joints[0].problem.as_deref(),
            Some("It is too close to the edge of Panel 1 to cut slots")
        );
        assert!(
            built
                .outline(floor)
                .unwrap()
                .as_ref()
                .unwrap()
                .holes
                .is_empty()
        );
        // Moved back to stand 3 mm in, it is jointed.
        design.move_panel(wall, [0.0, 1.0, 0.0], false).unwrap();
        let built = build(design.document());
        assert_eq!(
            (built.joints[0].kind, built.joints[0].finger_count),
            (Made::TabSlot, 9)
        );
        assert_eq!(
            built.outline(floor).unwrap().as_ref().unwrap().holes.len(),
            4
        );
        // Chosen as butt, nothing is cut and there is no warning.
        design
            .set_joint(wall, floor, JointKind::Butt, None, None)
            .unwrap();
        let built = build(design.document());
        assert_eq!(
            (built.joints[0].kind, built.joints[0].problem.clone()),
            (Made::Butt, None)
        );
        assert_eq!(
            built.outline(wall).unwrap().as_ref().unwrap().outer.len(),
            4
        );
        assert!(crate::flat::flat(design.document()).warnings.is_empty());
    }

    /// A 200 × 120 × 80 box with two dividers crossing in it: one across, one front to back.
    fn crossed(t: f64) -> (History, PanelId, PanelId) {
        let mut design = boxed(200.0, 120.0, 80.0, t, FloorFit::Under);
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        let across = design
            .add_divider_reaching(ids[3], [t, 50.0, 30.0], true)
            .unwrap();
        design.set_panel_size(across, 1.0, 54.0).unwrap();
        design.end_stroke();
        let along = design
            .add_divider_reaching(ids[1], [70.0, t, 30.0], true)
            .unwrap();
        design.set_panel_size(along, 1.0, 54.0).unwrap();
        design.end_stroke();
        (design, across, along)
    }

    #[test]
    fn dividers_that_cross_are_each_slotted_half_way() {
        let (design, across, along) = crossed(3.0);
        let built = build(design.document());
        let lap = built
            .joints
            .iter()
            .find(|j| j.meeting == Meeting::Cross)
            .unwrap();
        // The earlier divider is slotted from above; the later one drops onto it.
        assert_eq!(
            (lap.panels, lap.kind, lap.length),
            ([across, along], Made::HalfLap, 54.0)
        );
        assert_eq!(lap.line, [[70.0, 50.0, 3.0], [70.0, 50.0, 57.0]]);
        assert!(lap.problem.is_none() && !lap.chosen);
        // Each is jointed to the floor and its two walls as well: 8 corners, 6 tees, 1 crossing.
        assert_eq!(built.joints.len(), 15);
        assert!(built.joints.iter().all(|j| j.problem.is_none()));

        let outer = |id: PanelId| built.outline(id).unwrap().as_ref().unwrap().outer.clone();
        let slot = |points: &[[f64; 2]], from_above: bool| {
            // The slot's two inner corners: at mid height, 27 mm above the divider's foot at 3.
            let inner: Vec<[f64; 2]> = points
                .iter()
                .copied()
                .filter(|p| (p[1] - 30.0).abs() < 1e-9)
                .collect();
            assert_eq!(inner.len(), 2, "one slot reaching mid height");
            let open_at = if from_above { 57.0 } else { 3.0 };
            assert!(
                points
                    .iter()
                    .any(|p| p[0] == inner[0][0] && p[1] == open_at)
            );
            (inner[0][0].min(inner[1][0]), inner[0][0].max(inner[1][0]))
        };
        // The slot in each is as wide as the other is thick, where the other passes.
        assert_eq!(slot(&outer(across), true), (68.5, 71.5));
        assert_eq!(slot(&outer(along), false), (48.5, 51.5));
        // The one slotted from below has no tab into the floor where its slot opens, and the floor no slot for one.
        let foot = built
            .joints
            .iter()
            .find(|j| j.panels[0] == along && j.names[1] == "Floor")
            .unwrap();
        assert_eq!(foot.kind, Made::TabSlot);
        let tabs_down = outer(along).iter().filter(|p| p[1] == 0.0).count() / 2;
        assert_eq!(
            tabs_down, 5,
            "six tabs along 114 mm, less the one where the slot is"
        );
        assert!(crate::flat::flat(design.document()).warnings.is_empty());
    }

    #[test]
    fn a_box_with_crossing_dividers_fills_its_space_exactly_once_everywhere() {
        for t in [3.0, 6.0] {
            let (design, _, _) = crossed(t);
            let doc = design.document();
            let built = build(doc);
            let slabs: Vec<_> = doc
                .panels
                .iter()
                .map(|p| space_of(doc, p.id).unwrap())
                .collect();
            let drawn = |p: [f64; 3]| {
                slabs
                    .iter()
                    .filter(|(lo, hi)| (0..3).all(|k| p[k] > lo[k] && p[k] < hi[k]))
                    .count()
            };
            let (step, mut wrong, mut both) = (0.83, 0, 0);
            let mut x: f64 = 0.11;
            while x < 200.0 {
                let mut y: f64 = 0.13;
                while y < 120.0 {
                    // Fine near either divider and near the walls; coarse in the open compartments.
                    let near = (x - 70.0).abs() < 8.0
                        || (y - 50.0).abs() < 8.0
                        || !(8.0..=112.0).contains(&y)
                        || !(8.0..=192.0).contains(&x);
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
        design
            .set_joint(along, across, JointKind::Finger, None, None)
            .unwrap();
        let built = build(design.document());
        let lap = built
            .joints
            .iter()
            .find(|j| j.meeting == Meeting::Cross)
            .unwrap();
        assert_eq!(
            (lap.panels, lap.kind, lap.chosen),
            ([along, across], Made::HalfLap, true)
        );
        // Now the first divider is slotted from below, so it is the one that gives up a floor tab.
        let tabs_down = |built: &Built, id: PanelId| {
            built
                .outline(id)
                .unwrap()
                .as_ref()
                .unwrap()
                .outer
                .iter()
                .filter(|p| p[1] == 0.0)
                .count()
                / 2
        };
        assert_eq!(
            (tabs_down(&before, across), tabs_down(&before, along)),
            (10, 5)
        );
        assert_eq!(
            (tabs_down(&built, across), tabs_down(&built, along)),
            (9, 6)
        );
        // Asking again in the other order swaps back; undo undoes each.
        design
            .set_joint(across, along, JointKind::Finger, None, None)
            .unwrap();
        assert_eq!(
            build(design.document())
                .joints
                .iter()
                .find(|j| j.meeting == Meeting::Cross)
                .unwrap()
                .panels,
            [across, along]
        );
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
        let stop = built
            .joints
            .iter()
            .find(|j| j.panels == [short, across])
            .unwrap();
        assert_eq!((stop.meeting, stop.kind), (Meeting::Tee, Made::TabSlot));
        // Reaching all the way, it crosses.
        design.delete_panel(short).unwrap();
        let long = design
            .add_divider_reaching(ids[1], [70.0, 3.0, 30.0], true)
            .unwrap();
        let built = build(design.document());
        assert_eq!(
            built
                .joints
                .iter()
                .find(|j| j.meeting == Meeting::Cross)
                .unwrap()
                .panels,
            [across, long]
        );
        assert_eq!(
            crate::scene::scene(design.document())
                .panels
                .iter()
                .find(|p| p.id == long)
                .unwrap()
                .size,
            [114.0, 77.0]
        );
    }

    #[test]
    fn an_edge_too_short_for_fingers_is_butt_jointed_with_the_reason() {
        let design = boxed(40.0, 40.0, 10.0, 3.0, FloorFit::Under);
        let built = build(design.document());
        // The corners are only 7 mm high: less than three thicknesses.
        let corner = built
            .joints
            .iter()
            .find(|j| j.names == ["Left wall", "Front wall"])
            .unwrap();
        assert_eq!(corner.kind, Made::Butt);
        assert_eq!(
            corner.problem.as_deref(),
            Some("This edge is too short for fingers as wide as the material is thick")
        );
        assert_eq!(
            built
                .joints
                .iter()
                .filter(|j| j.kind == Made::Finger)
                .count(),
            4
        );
        assert_eq!(crate::flat::flat(design.document()).warnings.len(), 4);
    }

    #[test]
    fn a_panel_narrower_than_twice_its_thickness_is_not_jointed_and_says_so() {
        // Walls 5 mm high in 3 mm material: under two thicknesses.
        let design = boxed(100.0, 80.0, 8.0, 3.0, FloorFit::Under);
        let built = build(design.document());
        assert_eq!(built.joints.len(), 8);
        assert!(built.joints.iter().all(|j| j.kind == Made::Butt));
        let foot = built
            .joints
            .iter()
            .find(|j| j.names == ["Front wall", "Floor"])
            .unwrap();
        assert_eq!(
            foot.problem.as_deref(),
            Some("Front wall is too narrow to joint: under twice the material thickness")
        );
        // Nothing is cut into any panel, and the flat parts say why, once.
        assert!(
            built
                .outlines
                .iter()
                .all(|(_, o)| o.as_ref().unwrap().outer.len() == 4)
        );
        let warnings = crate::flat::flat(design.document()).warnings;
        assert_eq!(
            warnings,
            [
                "Front wall, Back wall, Left wall and Right wall are too narrow to joint: under twice the material thickness"
            ]
        );
        // One narrow panel is named on its own.
        let mut one = new_design();
        one.add_panel([0.0, 0.0], [100.0, 60.0]).unwrap();
        one.end_stroke();
        one.add_panel_on(Plane::facing_front(0.0), [0.0, 0.0], [100.0, 5.0])
            .unwrap();
        assert_eq!(
            crate::flat::flat(one.document()).warnings,
            ["Panel 2 is too narrow to joint: under twice the material thickness"]
        );

        // At exactly two thicknesses a wall is jointed; a hair under, it is not.
        for (height, jointed) in [(9.0, true), (8.99, false)] {
            let design = boxed(100.0, 80.0, height, 3.0, FloorFit::Under);
            let built = build(design.document());
            let foot = built
                .joints
                .iter()
                .find(|j| j.names == ["Front wall", "Floor"])
                .unwrap();
            assert_eq!(
                foot.kind == Made::Finger,
                jointed,
                "walls {} mm high",
                height - 3.0
            );
        }
        // A panel the user made butt by choice carries no warning.
        let mut design = boxed(100.0, 80.0, 40.0, 3.0, FloorFit::Under);
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        design
            .set_joint(ids[1], ids[0], JointKind::Butt, None, None)
            .unwrap();
        assert!(crate::flat::flat(design.document()).warnings.is_empty());
    }

    #[test]
    fn one_choice_can_be_given_to_many_joints_as_one_undo_step() {
        let mut design = boxed(200.0, 120.0, 80.0, 3.0, FloorFit::Under);
        let ids: Vec<PanelId> = design.document().panels.iter().map(|p| p.id).collect();
        let (floor, front, left) = (ids[0], ids[1], ids[3]);
        design
            .set_joint(left, front, JointKind::Finger, Some(15.0), None)
            .unwrap();
        let view = build(design.document())
            .joints
            .into_iter()
            .find(|j| j.panels == [left, front])
            .unwrap();
        assert_eq!(
            (view.asked_width, view.asked_count, view.finger_count),
            (Some(15.0), None, 5)
        );

        // Every joint on the floor.
        let on_floor: Vec<[PanelId; 2]> = build(design.document())
            .joints
            .iter()
            .filter(|j| j.panels.contains(&floor))
            .map(|j| j.panels)
            .collect();
        assert_eq!(on_floor.len(), 4);
        design
            .set_joints(&on_floor, JointKind::Finger, Some(15.0), None)
            .unwrap();
        assert_eq!(design.next_undo(), Some("Change joints"));
        let built = build(design.document());
        let counts: Vec<u32> = built
            .joints
            .iter()
            .filter(|j| j.panels.contains(&floor))
            .map(|j| j.finger_count)
            .collect();
        assert_eq!(counts, [13, 13, 7, 7]);
        assert_eq!(design.document().joints.len(), 5);

        // Every joint in the design, including ones already chosen.
        let all: Vec<[PanelId; 2]> = built.joints.iter().map(|j| j.panels).collect();
        design
            .set_joints(&all, JointKind::Butt, None, None)
            .unwrap();
        assert!(
            build(design.document())
                .joints
                .iter()
                .all(|j| j.kind == Made::Butt && j.chosen)
        );
        assert_eq!(design.document().joints.len(), 8);
        // The same again is not an edit; one bad pair refuses the lot.
        design
            .set_joints(&all, JointKind::Butt, None, None)
            .unwrap();
        assert_eq!(
            design
                .undo_labels()
                .filter(|l| *l == "Change joints")
                .count(),
            2
        );
        let before = design.document().clone();
        let mut bad = all.clone();
        bad.push([ids[3], ids[4]]);
        assert_eq!(
            design
                .set_joints(&bad, JointKind::Finger, None, None)
                .unwrap_err()
                .to_string(),
            "Those two panels do not meet"
        );
        assert_eq!(design.document(), &before);

        design.undo();
        assert_eq!(
            build(design.document())
                .joints
                .iter()
                .filter(|j| j.kind == Made::Butt)
                .count(),
            0
        );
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
            assert_eq!(
                sizes,
                [
                    [200.0, 120.0],
                    [200.0, 80.0],
                    [200.0, 80.0],
                    [120.0, 80.0],
                    [120.0, 80.0]
                ]
            );
            for part in parts {
                assert_eq!(part.cuts.len(), 1);
                let cut = &part.cuts[0];
                let span = |k: usize| {
                    cut.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max)
                        - cut.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min)
                };
                assert!(
                    (span(0) - part.size[0] - kerf).abs() < 1e-6
                        && (span(1) - part.size[1] - kerf).abs() < 1e-6,
                    "{}",
                    part.name
                );
            }
        }
    }
}
