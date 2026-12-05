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
        press_clearance: -0.05,
        loose_clearance: 0.05,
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
        press_clearance: -0.05,
        loose_clearance: 0.05,
    };
    history.apply("Add material", Edit::add(Item::Material(material))).map_err(|e| e.to_string())?;
    history.add_box(shape).map_err(|e| e.to_string())?;
    history.end_stroke();
    Ok(history)
}

/// The same box with `dividers` standing across it, evenly spaced from front
/// to back, and `crossing` more running front to back through them, evenly
/// spaced from left to right. Each is three quarters of the walls' height.
/// They are placed the way the Divider tool places them: pressed on a wall,
/// and held between it and the wall it faces.
pub fn divided_box(shape: crate::boxes::BoxShape, thickness: f64, kerf: f64, dividers: u32, crossing: u32) -> Result<History, String> {
    let mut history = open_box(shape, thickness, kerf)?;
    let outside = crate::rect::Rect::spanning(shape.a, shape.b);
    let rise = (shape.height - thickness) * 0.75;
    let (front_wall, left_wall) = (history.document().panels[1].id, history.document().panels[3].id);
    // Along the box's length, then along its width.
    for (wall, count, axis) in [(left_wall, dividers, 1), (front_wall, crossing, 0)] {
        let inside = outside.max[axis] - outside.min[axis] - 2.0 * thickness;
        for i in 1..=count {
            // The middle of each divider sits at an even share of the inside.
            let middle = outside.min[axis] + thickness + inside * f64::from(i) / f64::from(count + 1);
            let mut pressed = [outside.min[0] + thickness, outside.min[1] + thickness, thickness + rise / 2.0];
            pressed[axis] = middle;
            let divider = history.add_divider_reaching(wall, pressed, true).map_err(|e| e.to_string())?;
            history.set_panel_size(divider, 1.0, rise).map_err(|e| e.to_string())?;
            history.end_stroke();
        }
    }
    Ok(history)
}

/// Cut the floor of a sample box, or its dividers, from a material of
/// another thickness, the way changing a panel's material in the app does.
/// The new material is otherwise a copy of the box's own.
pub fn recut(history: &mut History, floor: Option<f64>, dividers: Option<f64>) -> Result<(), String> {
    let ids: Vec<crate::PanelId> = history.document().panels.iter().map(|p| p.id).collect();
    let like = crate::library::LibraryEntry::of(&history.document().materials[0]);
    for (thickness, name, panels) in [(floor, "Floor stock", &ids[..1]), (dividers, "Divider stock", &ids[5.min(ids.len())..])] {
        let Some(thickness) = thickness else { continue };
        if panels.is_empty() {
            continue;
        }
        let entry = crate::library::LibraryEntry { name: name.into(), thickness, ..like.clone() };
        let material = history.add_material(&entry).map_err(|e| e.to_string())?;
        history.set_panels_material(panels, material).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// One corner to cut and try: two short walls that meet at an angle, and a
/// flat gauge with the same angle to hold inside the corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TestCorner {
    /// The angle between the walls, in degrees, measured inside the corner.
    pub angle: f64,
    /// How long each wall is drawn, along its inside face, in mm.
    pub length: f64,
    /// How many small round holes mark each of its three pieces, so that the
    /// pieces of several corners can be told apart off the laser.
    pub marks: u32,
    /// How far the whole corner is turned on the ground, in degrees. Turned
    /// by nothing, one of its walls is squared up with the world's axes.
    pub turned: f64,
}

/// The corners a polygon box can have, each as a pair of walls `height` high
/// with a gauge beside it, set out in a row. `clearance` is the room a snug
/// joint is given in this material.
pub fn test_corners(corners: &[TestCorner], height: f64, thickness: f64, kerf: f64, clearance: f64) -> Result<History, EditError> {
    use crate::model::{Entity, Shape};
    let mut history = History::new(Document::new("Test corners"));
    let material = Material {
        id: MaterialId(history.allocate_id()),
        name: "Birch ply".into(),
        thickness,
        kerf,
        sheet: SheetSize { width: 600.0, length: 400.0 },
        grain: Grain::None,
        joint_clearance: clearance,
        press_clearance: clearance - 0.05,
        loose_clearance: clearance + 0.05,
    };
    let material_id = material.id;
    history.apply("Add material", Edit::add(Item::Material(material)))?;

    let add = |history: &mut History, name: String, plane: Plane, shapes: Vec<Shape>| -> Result<PanelId, EditError> {
        let sketch = SketchId(history.allocate_id());
        let entities = shapes.into_iter().map(|shape| Entity { id: EntityId(history.allocate_id()), shape }).collect();
        let outline = Sketch { id: sketch, name: format!("{name} outline"), plane, entities };
        let panel = Panel { id: PanelId(history.allocate_id()), name: name.clone(), sketch, material: material_id, thickness_side: ThicknessSide::Positive };
        let id = panel.id;
        history.apply(format!("Add {name}"), Edit::Group(vec![Edit::add(Item::Sketch(outline)), Edit::add(Item::Panel(panel))]))?;
        Ok(id)
    };
    let closed = |corners: &[[f64; 2]]| (0..corners.len()).map(|i| Shape::Line { from: corners[i], to: corners[(i + 1) % corners.len()] }).collect::<Vec<_>>();

    let longest = corners.iter().map(|c| c.length).fold(0.0, f64::max);
    for (k, corner) in corners.iter().enumerate() {
        let label = format!("{}°", (corner.angle * 10.0).round() / 10.0);
        // The inside corner of this pair, on the ground.
        let at = [0.0, k as f64 * (2.0 * longest + 40.0)];
        let (sin, cos) = corner.turned.to_radians().sin_cos();
        let turned = |v: [f64; 2]| [v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos];
        let upright = |origin: [f64; 2], x: [f64; 2]| Plane { origin: [origin[0], origin[1], 0.0], x_axis: [x[0], x[1], 0.0], y_axis: [0.0, 0.0, 1.0] };
        // Holes in a row at half height, clear of the end that is jointed.
        let wall = |holes_from: f64, step: f64| {
            let mut shapes = closed(&[[0.0, 0.0], [corner.length, 0.0], [corner.length, height], [0.0, height]]);
            shapes.extend((0..corner.marks).map(|m| Shape::Circle { center: [holes_from + step * f64::from(m), height / 2.0], radius: 1.5 }));
            shapes
        };
        // The first wall runs up to the corner, with the inside of the corner
        // on its left. Its outline is drawn on its inside face.
        let along = turned([1.0, 0.0]);
        let start = [at[0] - along[0] * corner.length, at[1] - along[1] * corner.length];
        add(&mut history, format!("{label} wall A"), upright(start, along), wall(10.0, 6.0))?;
        // The second runs away from the corner, at the angle to the first.
        let (s, c) = corner.angle.to_radians().sin_cos();
        add(&mut history, format!("{label} wall B"), upright(at, turned([-c, s])), wall(corner.length - 10.0, -6.0))?;
        // The gauge: a triangle with the corner's angle at its point, lying flat beside them.
        let leg = 40.0;
        let mut gauge = closed(&[[0.0, 0.0], [leg, 0.0], [leg * c, leg * s]]);
        gauge.extend((0..corner.marks).map(|m| Shape::Circle { center: [8.0 + 4.5 * f64::from(m), 4.0], radius: 1.2 }));
        let beside = Plane { origin: [at[0] + longest + 60.0, at[1], 0.0], ..Plane::ground() };
        add(&mut history, format!("{label} gauge"), beside, gauge)?;
    }
    Ok(history)
}

/// An open box on a floor with `sides` equal sides, each corner `radius` from
/// its centre, made the way the Walls tool makes one: the floor first, then a
/// wall raised on every edge. `height` is the box's height, outside.
/// `clearance` is the room a snug joint is given in this material.
pub fn polygon_box(sides: u32, radius: f64, height: f64, thickness: f64, kerf: f64, clearance: f64) -> Result<History, String> {
    use crate::model::{Entity, Shape};
    if sides < 3 {
        return Err("A box needs at least three sides".into());
    }
    let mut history = History::new(Document::new("Sample polygon box"));
    let material = Material {
        id: MaterialId(history.allocate_id()),
        name: "Birch ply".into(),
        thickness,
        kerf,
        sheet: SheetSize { width: 600.0, length: 400.0 },
        grain: Grain::None,
        joint_clearance: clearance,
        press_clearance: clearance - 0.05,
        loose_clearance: clearance + 0.05,
    };
    let material_id = material.id;
    history.apply("Add material", Edit::add(Item::Material(material))).map_err(|e| e.to_string())?;
    // Counter-clockwise, with one side along the front.
    let corner = |k: u32| {
        let turn = (360.0 * f64::from(k) / f64::from(sides) - 90.0 - 180.0 / f64::from(sides)).to_radians();
        [radius + radius * turn.cos(), radius + radius * turn.sin()]
    };
    let sketch = SketchId(history.allocate_id());
    let entities: Vec<Entity> = (0..sides).map(|k| Entity { id: EntityId(history.allocate_id()), shape: Shape::Line { from: corner(k), to: corner((k + 1) % sides) } }).collect();
    let edges: Vec<EntityId> = entities.iter().map(|e| e.id).collect();
    let outline = Sketch { id: sketch, name: "Floor outline".into(), plane: Plane::ground(), entities };
    let floor = Panel { id: PanelId(history.allocate_id()), name: "Floor".into(), sketch, material: material_id, thickness_side: ThicknessSide::Positive };
    let floor_id = floor.id;
    history.apply("Draw floor", Edit::Group(vec![Edit::add(Item::Sketch(outline)), Edit::add(Item::Panel(floor))])).map_err(|e| e.to_string())?;
    history.add_walls(floor_id, &edges, height).map_err(|e| e.to_string())?;
    history.end_stroke();
    Ok(history)
}
