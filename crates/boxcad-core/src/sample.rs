//! A ready-made design for tests, the command-line tool, and the app before it
//! has drawing tools.

use crate::edit::{Edit, EditError, Item};
use crate::history::History;
use crate::id::{EntityId, MaterialId, PanelId, SketchId};
use crate::model::{Document, Grain, Material, Panel, Plane, SheetSize, Sketch, ThicknessSide};

/// One rectangular panel lying on the ground with a corner at the origin,
/// built the way the app builds things: through edits. Sizes are millimeters.
pub fn one_panel(width: f64, length: f64, thickness: f64, kerf: f64) -> Result<History, EditError> {
    one_panel_on(Plane::ground(), width, length, thickness, kerf)
}

/// The same panel on any plane, with a corner at the plane's origin: lying
/// flat or standing upright.
pub fn one_panel_on(plane: Plane, width: f64, length: f64, thickness: f64, kerf: f64) -> Result<History, EditError> {
    let mut history = History::new(Document::new("Sample panel"));

    let material = Material {
        id: MaterialId(history.allocate_id()),
        name: "Birch ply".into(),
        thickness,
        kerf,
        sheet: SheetSize { width: 600.0, length: 400.0 },
        grain: Grain::None,
        joint_clearance: 0.0,
    };
    let material_id = material.id;
    history.apply("Add material", Edit::add(Item::Material(material)))?;

    let sketch_id = SketchId(history.allocate_id());
    let sides = std::array::from_fn(|_| EntityId(history.allocate_id()));
    let outline =
        Sketch::rectangle(sketch_id, "Panel outline", plane, [0.0, 0.0], width, length, sides);
    let panel = Panel {
        id: PanelId(history.allocate_id()),
        name: "Panel".into(),
        sketch: sketch_id,
        material: material_id,
        thickness_side: ThicknessSide::Positive,
    };
    history.apply(
        "Draw panel",
        Edit::Group(vec![Edit::add(Item::Sketch(outline)), Edit::add(Item::Panel(panel))]),
    )?;
    Ok(history)
}

/// An open box of one material standing at the origin, made the way the Box
/// tool makes it. Sizes are the box's outside, in millimeters.
pub fn open_box(shape: crate::boxes::BoxShape, thickness: f64, kerf: f64) -> Result<History, String> {
    let mut history = History::new(Document::new("Sample box"));
    let material = Material {
        id: MaterialId(history.allocate_id()),
        name: "Birch ply".into(),
        thickness,
        kerf,
        sheet: SheetSize { width: 600.0, length: 400.0 },
        grain: Grain::None,
        joint_clearance: 0.0,
    };
    history.apply("Add material", Edit::add(Item::Material(material))).map_err(|e| e.to_string())?;
    history.add_box(shape).map_err(|e| e.to_string())?;
    history.end_stroke();
    Ok(history)
}

/// The same box with `dividers` panels standing across it, evenly spaced from
/// front to back, each three quarters of the walls' height. They are drawn
/// the way a user would place them: touching the floor and both side walls.
pub fn divided_box(shape: crate::boxes::BoxShape, thickness: f64, kerf: f64, dividers: u32) -> Result<History, String> {
    let mut history = open_box(shape, thickness, kerf)?;
    let outside = crate::rect::Rect::spanning(shape.a, shape.b);
    let inside = outside.length() - 2.0 * thickness;
    let rise = (shape.height - thickness) * 0.75;
    for i in 1..=dividers {
        // The middle of each divider sits at an even share of the inside length.
        let middle = outside.min[1] + thickness + inside * f64::from(i) / f64::from(dividers + 1);
        let plane = Plane::facing_front(middle + thickness / 2.0);
        let (a, b) = ([outside.min[0] + thickness, thickness], [outside.max[0] - thickness, thickness + rise]);
        history.add_panel_on(plane, a, b).map_err(|e| e.to_string())?;
        history.end_stroke();
    }
    Ok(history)
}
