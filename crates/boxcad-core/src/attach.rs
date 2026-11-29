//! Attachments: how a wall holds on to the floor it stands on.
//!
//! A wall attached to a floor's edge stands on the floor along that edge, its
//! outer face level with the edge. Whenever the floor changes, each of its
//! walls is put back where the rule says it belongs, so a box stays a box when
//! it is resized or moved, or when its material gets thicker. Walls on the
//! front and back edges run the floor's full width; walls on the left and
//! right edges fit between whichever of those are there.
//!
//! The rule only works one way: the floor leads and the walls follow. A change
//! made to an attached wall is turned into a change to the floor first; see
//! [`floor_side_moved_by`].

use crate::edit::{Edit, Item};
use crate::id::PanelId;
use crate::model::{Attachment, Document, Panel, Plane, Sketch, ThicknessSide};
use crate::rect::{Rect, Side, rect_of, reshaped, side_of};

/// Why the walls could not follow their floor.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum AttachError {
    #[error("The floor would be too small for its walls")]
    FloorTooSmall,
}

/// A floor an attachment can work with: a rectangle lying level, drawn with
/// its x along the world's X and its y along the world's Y.
struct Floor {
    rect: Rect,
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
    let rect = rect_of(sketch)?;
    let at = sketch.plane.origin;
    let rect = Rect { min: [rect.min[0] + at[0], rect.min[1] + at[1]], max: [rect.max[0] + at[0], rect.max[1] + at[1]] };
    Some(Floor { rect, top: at[2] + lift })
}

/// Whether a panel can carry walls: a rectangle lying level.
pub fn is_floor(document: &Document, id: PanelId) -> bool {
    floor_of(document, id).is_some()
}

/// How far a floor's upper face is above its underside.
pub fn floor_depth(document: &Document, id: PanelId) -> Option<f64> {
    let panel = document.panel(id)?;
    floor_of(document, id).map(|_| document.material(panel.material).map_or(0.0, |m| m.thickness))
}

/// Which side of its floor an attached wall stands on.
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
    let side = side_of_attachment(document, attachment)?;
    let ([x0, y0], [x1, y1]) = (floor.rect.min, floor.rect.max);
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
    let (foot, head) = (floor.top, floor.top + height);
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

/// The edits that put every attached wall back where its floor says it
/// belongs. Each wall keeps its height. Empty when nothing is out of place.
pub fn settle(document: &Document) -> Result<Vec<Edit>, AttachError> {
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
    Ok(edits)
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
    let floor = floor_of(document, attachment.to)?;
    let side = side_of_attachment(document, attachment)?;
    let wall = document.panel(attachment.panel)?;
    let now = rect_of(document.sketch(wall.sketch)?)?;
    let mut rect = floor.rect;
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
