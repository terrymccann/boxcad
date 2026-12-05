//! Attachments: how a wall holds on to the floor it stands on.
//!
//! A wall attached to a floor's edge stands on the floor along that edge, its
//! outer face level with the edge. Whenever the floor changes, each of its
//! walls is put back where the rule says it belongs, so a box stays a box when
//! it is resized or moved, or when its material gets thicker.
//!
//! On a rectangular floor, walls on the front and back edges run the floor's
//! full width; walls on the left and right edges fit between whichever of
//! those are there. On a floor of any other outline a wall can stand on any
//! straight edge, and at a corner of the floor two walls are treated alike:
//! each stops where its inside face meets the other's, and the joint between
//! them shares the corner. See [`wall_place`].
//!
//! A box's overall height holds. When a floor gets thicker or thinner, the
//! walls standing on it, and the dividers between them, get shorter or taller
//! by the same amount, so their tops stay where they were; see [`hold_height`].
//!
//! The rule only works one way: the floor leads and the walls follow. A change
//! made to an attached wall is turned into a change to the floor first; see
//! [`floor_side_moved_by`].

use crate::edit::{Edit, Item};
use crate::id::PanelId;
use crate::joints::solid_of;
use crate::id::EntityId;
use crate::model::{Along, Attachment, Document, Panel, Plane, Sketch, Span, ThicknessSide};
use crate::rect::{Rect, Side, rect_of, reshaped, side_of};

/// Why the walls could not follow their floor.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum AttachError {
    #[error("The floor would be too small for its walls")]
    FloorTooSmall,
    #[error("There would be no room left for a divider")]
    NoRoomForDivider,
    #[error("The floor would be as thick as the box is tall. Make the box taller first")]
    FloorTooThick,
}

/// A floor an attachment can work with: a panel lying level, drawn with its
/// x along the world's X and its y along the world's Y.
struct Floor {
    /// Its outline, if that is a rectangle, in the world's x and y.
    rect: Option<Rect>,
    /// The corners of its outline in the world's x and y, counter-clockwise,
    /// and for each the drawn line that runs from it to the next.
    corners: Vec<[f64; 2]>,
    lines: Vec<Option<EntityId>>,
    /// The height of its upper face, which walls stand on.
    top: f64,
}

fn floor_of(document: &Document, id: PanelId) -> Option<Floor> {
    let panel = document.panel(id)?;
    let sketch = document.sketch(panel.sketch)?;
    let thickness = document.material(panel.material)?.thickness;
    let level = Plane { origin: sketch.plane.origin, ..Plane::ground() };
    if sketch.plane != level {
        return None;
    }
    let lift = match panel.thickness_side {
        ThicknessSide::Positive => thickness,
        ThicknessSide::Negative => 0.0,
    };
    let at = sketch.plane.origin;
    let rect = rect_of(sketch).map(|rect| Rect { min: [rect.min[0] + at[0], rect.min[1] + at[1]], max: [rect.max[0] + at[0], rect.max[1] + at[1]] });
    let traced = crate::outline::traced(sketch).ok()?;
    let corners = traced.outer.iter().map(|corner| [corner.at[0] + at[0], corner.at[1] + at[1]]).collect();
    let lines = traced.outer.iter().map(|corner| corner.edge).collect();
    Some(Floor { rect, corners, lines, top: at[2] + lift })
}

/// Whether a panel can carry walls: one that lies level, whatever its outline.
pub fn is_floor(document: &Document, id: PanelId) -> bool {
    floor_of(document, id).is_some()
}

/// Whether a panel is a floor whose outline is a rectangle: the only kind
/// whose walls can be pulled in and out to resize it.
pub fn is_rectangular_floor(document: &Document, id: PanelId) -> bool {
    floor_of(document, id).is_some_and(|floor| floor.rect.is_some())
}

/// Whether a floor has this straight edge for a wall to stand on.
pub fn has_edge(document: &Document, floor: PanelId, edge: EntityId) -> bool {
    floor_of(document, floor).is_some_and(|floor| floor.lines.contains(&Some(edge)))
}

/// How far a floor's upper face is above its underside.
pub fn floor_depth(document: &Document, id: PanelId) -> Option<f64> {
    let panel = document.panel(id)?;
    floor_of(document, id).map(|_| document.material(panel.material).map_or(0.0, |m| m.thickness))
}

/// Which side of a rectangular floor an attached wall stands on.
pub fn side_of_attachment(document: &Document, attachment: &Attachment) -> Option<Side> {
    let floor = document.panel(attachment.to)?;
    side_of(document.sketch(floor.sketch)?, attachment.edge)
}

/// The attachment that holds a panel to a floor, if it is an attached wall.
pub fn attachment_of(document: &Document, wall: PanelId) -> Option<&Attachment> {
    document.attachments.iter().find(|a| a.panel == wall)
}

/// Where a wall belongs: the plane its outline is drawn on, the outline, and
/// which way it thickens. `height` is how far it rises above the floor.
pub fn wall_place(document: &Document, attachment: &Attachment, height: f64) -> Option<(Plane, Rect, ThicknessSide)> {
    let floor = floor_of(document, attachment.to)?;
    let (foot, head) = (floor.top, floor.top + height);
    let Some(rect) = floor.rect else { return wall_place_on_any_edge(document, &floor, attachment, foot, head) };
    let side = side_of_attachment(document, attachment)?;
    let ([x0, y0], [x1, y1]) = (rect.min, rect.max);
    // How far a wall on the left or right stops short at each end: the
    // thickness of the wall standing on the front edge, and on the back edge.
    let thickness_on = |wanted: Side| {
        document
            .attachments
            .iter()
            .filter(|other| other.to == attachment.to && side_of_attachment(document, other) == Some(wanted))
            .filter_map(|other| document.material(document.panel(other.panel)?.material))
            .map(|m| m.thickness)
            .fold(0.0, f64::max)
    };
    use ThicknessSide::{Negative, Positive};
    Some(match side {
        Side::MinY => (Plane::facing_front(y0), Rect { min: [x0, foot], max: [x1, head] }, Negative),
        Side::MaxY => (Plane::facing_front(y1), Rect { min: [x0, foot], max: [x1, head] }, Positive),
        Side::MinX | Side::MaxX => {
            let rect = Rect { min: [y0 + thickness_on(Side::MinY), foot], max: [y1 - thickness_on(Side::MaxY), head] };
            if side == Side::MinX { (Plane::facing_side(x0), rect, Positive) } else { (Plane::facing_side(x1), rect, Negative) }
        }
    })
}

/// Where a wall belongs on a floor that is not a rectangle. It is drawn on
/// its outside face, which is level with the floor's edge, with its own x
/// running the way the edge does going counter-clockwise round the floor, and
/// it thickens inward.
///
/// At each end it stops short of the floor's corner by [`inset`]: where its
/// inside face meets the inside face of the wall on the next edge, so that
/// the two share the corner and neither runs past the other.
fn wall_place_on_any_edge(document: &Document, floor: &Floor, attachment: &Attachment, foot: f64, head: f64) -> Option<(Plane, Rect, ThicknessSide)> {
    let count = floor.corners.len();
    let index = floor.lines.iter().position(|line| *line == Some(attachment.edge))?;
    let thickness_of = |wall: PanelId| document.material(document.panel(wall)?.material).map(|m| m.thickness);
    let own = thickness_of(attachment.panel)?;
    // The thickness of the wall standing on another edge of this floor, if one does.
    let wall_on = |edge: usize| {
        let line = floor.lines[edge]?;
        document.attachments.iter().find(|other| other.to == attachment.to && other.edge == line).and_then(|other| thickness_of(other.panel))
    };
    let (from, to) = (floor.corners[index], floor.corners[(index + 1) % count]);
    let (before, after) = (floor.corners[(index + count - 1) % count], floor.corners[(index + 2) % count]);
    let toward = |a: [f64; 2], b: [f64; 2]| {
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        (length > 0.0).then(|| [(b[0] - a[0]) / length, (b[1] - a[1]) / length])
    };
    let along = toward(from, to)?;
    let length = (to[0] - from[0]).hypot(to[1] - from[1]);
    // At each end: the way this edge leaves the corner, the way the next edge
    // does, and whether the floor's corner there points outward.
    let turn = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    let start = toward(from, before).map_or(0.0, |other| inset(own, wall_on((index + count - 1) % count), along, other, turn(along, other) > 0.0));
    let back = [-along[0], -along[1]];
    let end = toward(to, after).map_or(0.0, |other| inset(own, wall_on((index + 1) % count), back, other, turn(other, back) > 0.0));
    let plane = Plane { origin: [from[0], from[1], 0.0], x_axis: [along[0], along[1], 0.0], y_axis: [0.0, 0.0, 1.0] };
    Some((plane, Rect { min: [start, foot], max: [length - end, head] }, ThicknessSide::Negative))
}

/// How far a wall `own` thick stops short of a corner of its floor, measured
/// along its edge. `mine` and `other` are the ways this edge and the next
/// leave the corner, and `next` is how thick the wall on that next edge is,
/// if there is one.
///
/// - Where the floor's corner points outward and the next edge has a wall,
///   the wall stops where its inside face meets that wall's inside face.
/// - With no wall on the next edge it runs to the corner, or as near as
///   keeps all of its foot on the floor when the corner is sharper than square.
/// - At an inside corner of the floor it runs to the corner. The two walls
///   there touch along that corner and neither is cut for the other.
fn inset(own: f64, next: Option<f64>, mine: [f64; 2], other: [f64; 2], outward: bool) -> f64 {
    let sin = (mine[0] * other[1] - mine[1] * other[0]).abs();
    let cos = mine[0] * other[0] + mine[1] * other[1];
    if !outward || sin < 1e-9 {
        return 0.0;
    }
    ((next.unwrap_or(0.0) + own * cos) / sin).max(0.0)
}

/// The edits that keep each box as tall as it was when a floor's thickness
/// has changed between `before` and `after`: every wall standing on that
/// floor, and every divider between such walls, has its top edge brought down
/// by as much as the floor's upper face rose, or up by as much as it fell.
/// [`settle`] then stands them on the floor at their new heights.
///
/// A floor that only moved, or changed size, is not a change of thickness and
/// is left to `settle` alone.
pub fn hold_height(before: &Document, after: &Document) -> Result<Vec<Edit>, AttachError> {
    // How far each floor's upper face rose because the floor itself got thicker.
    let rise_of = |floor: PanelId| {
        let (was, is) = (floor_depth(before, floor)?, floor_depth(after, floor)?);
        let thickens_upward = |d: &Document| d.panel(floor).map(|p| p.thickness_side) == Some(ThicknessSide::Positive);
        ((was - is).abs() > 1e-12 && thickens_upward(before) && thickens_upward(after)).then_some(is - was)
    };
    // The walls on those floors, then the dividers between panels already found.
    let mut rises: Vec<(PanelId, f64)> = Vec::new();
    for attachment in &after.attachments {
        if let Some(rise) = rise_of(attachment.to) {
            rises.push((attachment.panel, rise));
        }
    }
    for _ in 0..after.spans.len() {
        let mut found = false;
        for span in &after.spans {
            let known = |id: PanelId| rises.iter().find(|(panel, _)| *panel == id).map(|(_, rise)| *rise);
            if known(span.panel).is_some() {
                continue;
            }
            if let Some(rise) = span.between.iter().find_map(|&side| known(side)) {
                rises.push((span.panel, rise));
                found = true;
            }
        }
        if !found {
            break;
        }
    }
    let mut edits = Vec::new();
    for (id, rise) in rises {
        let Some(panel) = after.panel(id) else { continue };
        let Some(sketch) = after.sketch(panel.sketch) else { continue };
        let Some(now) = rect_of(sketch) else { continue };
        if now.length() - rise <= 0.0 {
            return Err(AttachError::FloorTooThick);
        }
        let shorter = Rect { min: now.min, max: [now.max[0], now.max[1] - rise] };
        if let Some(reshaped) = reshaped(sketch, shorter) {
            edits.push(Edit::Replace(Item::Sketch(reshaped)));
        }
    }
    Ok(edits)
}

/// The edits that put every attached wall and divider back where it belongs.
/// Each keeps its height. Empty when nothing is out of place.
///
/// Walls follow their floor, dividers follow the walls they run between, and a
/// divider may run between other dividers, so the rules are applied until
/// nothing more moves.
pub fn settle(document: &Document) -> Result<Vec<Edit>, AttachError> {
    let mut settled = document.clone();
    let mut all = Vec::new();
    // Each pass settles at least one more link of the longest chain.
    for _ in 0..=document.spans.len() + 1 {
        let edits = settle_once(&settled)?;
        if edits.is_empty() {
            break;
        }
        for edit in &edits {
            // These only replace sketches and panels that are there.
            settled.apply(edit.clone()).map_err(|_| AttachError::FloorTooSmall)?;
        }
        all.extend(edits);
    }
    Ok(all)
}

fn settle_once(document: &Document) -> Result<Vec<Edit>, AttachError> {
    let mut edits = Vec::new();
    for attachment in &document.attachments {
        let Some(panel) = document.panel(attachment.panel) else { continue };
        let Some(sketch) = document.sketch(panel.sketch) else { continue };
        let Some(now) = rect_of(sketch) else { continue };
        let Some((plane, rect, side)) = wall_place(document, attachment, now.length()) else { continue };
        if rect.width() <= 0.0 {
            return Err(AttachError::FloorTooSmall);
        }
        if let Some(moved) = placed(sketch, plane, rect) {
            edits.push(Edit::Replace(Item::Sketch(moved)));
        }
        if panel.thickness_side != side {
            edits.push(Edit::Replace(Item::Panel(Panel { thickness_side: side, ..panel.clone() })));
        }
    }
    for span in &document.spans {
        let Some(panel) = document.panel(span.panel) else { continue };
        let Some(sketch) = document.sketch(panel.sketch) else { continue };
        let Some(now) = rect_of(sketch) else { continue };
        let Some(room) = room_between(document, span.between, span.panel) else { continue };
        let Some(thickness) = document.material(panel.material).map(|m| m.thickness) else { continue };
        if room.far - room.near <= 0.0 || room.to - room.from < thickness {
            return Err(AttachError::NoRoomForDivider);
        }
        let (plane, rect) = room.divider_place(span.at, thickness, now.length());
        if let Some(moved) = placed(sketch, plane, rect) {
            edits.push(Edit::Replace(Item::Sketch(moved)));
        }
        if panel.thickness_side != ThicknessSide::Positive {
            edits.push(Edit::Replace(Item::Panel(Panel { thickness_side: ThicknessSide::Positive, ..panel.clone() })));
        }
    }
    Ok(edits)
}

/// The space between two panels that face each other, which a divider can
/// stand across.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    /// The world axis a divider's thickness runs along: 0 for X, 1 for Y.
    pub across: usize,
    /// The inner faces of the two panels, along the other level axis.
    pub near: f64,
    pub far: f64,
    /// Where the clear space starts and ends along `across`.
    pub from: f64,
    pub to: f64,
    /// The height a divider stands on, and the height the lower panel reaches.
    pub foot: f64,
    pub top: f64,
}

impl Room {
    /// Where a divider's nearer face is, given its place and thickness. It is
    /// kept inside the room.
    pub fn face(&self, at: Along, thickness: f64) -> f64 {
        let face = match at {
            Along::Offset(distance) => self.from + distance,
            Along::Share(share) => self.from + share * (self.to - self.from) - thickness / 2.0,
        };
        face.clamp(self.from, (self.to - thickness).max(self.from))
    }

    /// The plane and outline of a divider `height` high standing in the room.
    fn divider_place(&self, at: Along, thickness: f64, height: f64) -> (Plane, Rect) {
        let face = self.face(at, thickness);
        let rect = Rect { min: [self.near, self.foot], max: [self.far, self.foot + height] };
        // Either way the panel thickens toward the far end of the room from `face`.
        if self.across == 1 { (Plane::facing_front(face + thickness), rect) } else { (Plane::facing_side(face), rect) }
    }
}

/// The room between two upright panels that face each other. `except` is the
/// divider being placed, which does not count as part of the room's edges.
pub fn room_between(document: &Document, between: [PanelId; 2], except: PanelId) -> Option<Room> {
    let (a, b) = (solid_of(document, between[0])?, solid_of(document, between[1])?);
    if a.normal != b.normal || a.normal == 2 {
        return None;
    }
    let (n, across) = (a.normal, 1 - a.normal);
    let (a, b) = if a.lo[n] <= b.lo[n] { (a, b) } else { (b, a) };
    let (near, far) = (a.hi[n], b.lo[n]);
    let (mut from, mut to) = (a.lo[across].max(b.lo[across]), a.hi[across].min(b.hi[across]));
    let (foot, top) = (a.lo[2].max(b.lo[2]), a.hi[2].min(b.hi[2]));
    // A wall standing across either end of the room takes its own thickness out of it.
    for other in &document.panels {
        if other.id == except || between.contains(&other.id) || document.spans.iter().any(|s| s.panel == other.id) {
            continue;
        }
        let Some(wall) = solid_of(document, other.id) else { continue };
        let crosses = wall.normal == across && wall.lo[n] < far && wall.hi[n] > near && wall.lo[2] < top && wall.hi[2] > foot;
        if !crosses {
            continue;
        }
        if (wall.lo[across] - from).abs() <= 1e-6 {
            from = wall.hi[across];
        }
        if (wall.hi[across] - to).abs() <= 1e-6 {
            to = wall.lo[across];
        }
    }
    Some(Room { across, near, far, from, to, foot, top })
}

/// The span that holds a panel between two others, if it is an attached divider.
pub fn span_of(document: &Document, divider: PanelId) -> Option<&Span> {
    document.spans.iter().find(|s| s.panel == divider)
}

/// A rectangular sketch redrawn on a plane as a rectangle, or `None` if it is
/// already exactly that.
fn placed(sketch: &Sketch, plane: Plane, rect: Rect) -> Option<Sketch> {
    let mut moved = reshaped(sketch, rect)?;
    moved.plane = plane;
    (&moved != sketch).then_some(moved)
}

/// A change to an attached wall, as the change to its floor that brings it
/// about. `wanted` is the outline the wall was asked to take, on its own
/// plane, and `out` is how far it was asked to move outward from the floor.
/// Returns the floor's new outline in the world's x and y, and the wall's new
/// height. The wall cannot leave its edge: lifting it, sliding it along the
/// edge or moving its foot does nothing.
pub fn floor_for_wall(document: &Document, attachment: &Attachment, wanted: Rect, out: f64, least: f64) -> Option<(Rect, f64)> {
    let floor = floor_of(document, attachment.to)?.rect?;
    let side = side_of_attachment(document, attachment)?;
    let wall = document.panel(attachment.panel)?;
    let now = rect_of(document.sketch(wall.sketch)?)?;
    let mut rect = floor;
    // Its ends, where they changed, carry the floor's neighbouring edges with them.
    let (low, high) = match side {
        Side::MinY | Side::MaxY => (Side::MinX, Side::MaxX),
        Side::MinX | Side::MaxX => (Side::MinY, Side::MaxY),
    };
    let along = if low == Side::MinX { 0 } else { 1 };
    if wanted.min[0] != now.min[0] {
        rect = rect.with_side_at(low, rect.min[along] + wanted.min[0] - now.min[0], least);
    }
    if wanted.max[0] != now.max[0] {
        rect = rect.with_side_at(high, rect.max[along] + wanted.max[0] - now.max[0], least);
    }
    // Moving outward carries the edge it stands on.
    if out != 0.0 {
        let at = match side {
            Side::MinX => rect.min[0] - out,
            Side::MaxX => rect.max[0] + out,
            Side::MinY => rect.min[1] - out,
            Side::MaxY => rect.max[1] + out,
        };
        rect = rect.with_side_at(side, at, least);
    }
    // Only its top edge changes its height.
    let height = (wanted.max[1] - now.min[1]).max(least);
    Some((rect, height))
}

/// A floor's sketch redrawn so that it covers `rect` in the world's x and y.
pub fn floor_redrawn(document: &Document, floor: PanelId, rect: Rect) -> Option<Sketch> {
    let sketch = document.sketch(document.panel(floor)?.sketch)?;
    let at = sketch.plane.origin;
    let own = Rect { min: [rect.min[0] - at[0], rect.min[1] - at[1]], max: [rect.max[0] - at[0], rect.max[1] - at[1]] };
    reshaped(sketch, own)
}

/// The world axis an attached wall faces along, and which way is outward.
pub fn outward(side: Side) -> (usize, f64) {
    match side {
        Side::MinX => (0, -1.0),
        Side::MaxX => (0, 1.0),
        Side::MinY => (1, -1.0),
        Side::MaxY => (1, 1.0),
    }
}
