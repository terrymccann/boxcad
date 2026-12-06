//! What the 3D view draws: every panel as a flat outline, where it sits in
//! space, and how thick it is. The interface extrudes these for display and
//! computes nothing else.

use crate::id::{EntityId, MaterialId, PanelId};
use crate::joints::{Built, JointView, build};
use crate::model::{Document, Shape, ThicknessSide};
use crate::outline::outline;
use serde::Serialize;

/// Everything in a design that can be drawn.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scene {
    pub panels: Vec<PanelView>,
    /// Every place two panels meet, and how they are joined there.
    pub joints: Vec<JointView>,
}

/// A straight edge of a panel that can be picked and dragged.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EdgeView {
    pub id: EntityId,
    /// Its ends, in the panel's own x and y.
    pub from: [f64; 2],
    pub to: [f64; 2],
}

/// A floor that is a polygon with equal sides and one side along the front:
/// what its card shows, all as outside sizes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PolygonView {
    pub sides: u32,
    /// Its centre, in the world's x and y.
    pub center: [f64; 2],
    /// How far each corner is from the centre.
    pub radius: f64,
    pub side_length: f64,
    pub box_width: f64,
    pub box_length: f64,
}

/// The floor edge a wall stands on.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct StandsOn {
    pub panel: PanelId,
    pub edge: EntityId,
}

/// Where a divider stands in the space it divides.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Divides {
    /// The two panels it runs between.
    pub between: [PanelId; 2],
    /// 0 or 1: the world axis it faces along, X or Y.
    pub across: usize,
    /// How far its nearer face is from the start of the space, and how wide the space is.
    pub distance: f64,
    pub room: f64,
    /// Whether it keeps its share of the space when the space changes size,
    /// rather than its distance from the start.
    pub keeps_share: bool,
}

/// One panel, ready to draw.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PanelView {
    pub id: PanelId,
    pub name: String,
    pub material: String,
    pub material_id: MaterialId,
    /// Millimeters, measured along `normal` from `origin`.
    pub thickness: f64,
    /// A point on the panel's lower face: the face the thickness grows from.
    pub origin: [f64; 3],
    /// Unit vectors placing the outline's x and y in space.
    pub x_axis: [f64; 3],
    pub y_axis: [f64; 3],
    /// The direction the thickness grows in: `x_axis` × `y_axis`.
    pub normal: [f64; 3],
    /// The outside edge with its joints cut, counter-clockwise, in the panel's own x and y.
    pub outline: Vec<[f64; 2]>,
    /// Holes, each clockwise.
    pub holes: Vec<Vec<[f64; 2]>>,
    /// The width and length the panel was drawn at, along its own x and y,
    /// before any joint added to it or cut into it.
    pub size: [f64; 2],
    /// Whether the outline is a plain rectangle, which can be sized by typing
    /// a width and length and by dragging its edges.
    pub rectangular: bool,
    /// The outline's straight edges.
    pub edges: Vec<EdgeView>,
    /// The polygon its outline is, if it lies level and has equal sides with
    /// one of them along the front. A square is one too.
    pub polygon: Option<PolygonView>,
    /// The floor edge this panel stands on and follows, if it is a wall attached to a floor.
    pub stands_on: Option<StandsOn>,
    /// Where this panel stands between two others, if it is a divider held between them.
    pub divides: Option<Divides>,
    /// Why the panel cannot be drawn, if it cannot. The outline is then empty.
    pub problem: Option<String>,
}

/// Work out what to draw for a document.
pub fn scene(document: &Document) -> Scene {
    scene_of(document, &build(document))
}

/// What to draw for a document whose joints have already been worked out.
pub fn scene_of(document: &Document, built: &Built) -> Scene {
    let panels = document
        .panels
        .iter()
        .filter_map(|panel| {
            // An edit is refused if it would leave a panel without these.
            let sketch = document.sketch(panel.sketch)?;
            let material = document.material(panel.material)?;
            let plane = sketch.plane;
            let normal = plane.normal();
            let origin = match panel.thickness_side {
                ThicknessSide::Positive => plane.origin,
                ThicknessSide::Negative => [0, 1, 2].map(|i| plane.origin[i] - normal[i] * material.thickness),
            };
            let (outer, holes, problem) = match built.outline(panel.id) {
                Some(Ok(o)) => (o.outer.clone(), o.holes.clone(), None),
                Some(Err(e)) => (Vec::new(), Vec::new(), Some(e.clone())),
                None => (Vec::new(), Vec::new(), Some("its outline is missing".to_owned())),
            };
            let size = outline(sketch).map_or([0.0, 0.0], |drawn| extent(&drawn.outer));
            let edges = sketch
                .entities
                .iter()
                .filter_map(|e| match e.shape {
                    Shape::Line { from, to } => Some(EdgeView { id: e.id, from, to }),
                    _ => None,
                })
                .collect();
            Some(PanelView {
                id: panel.id,
                name: panel.name.clone(),
                material: material.name.clone(),
                material_id: material.id,
                thickness: material.thickness,
                origin,
                x_axis: plane.x_axis,
                y_axis: plane.y_axis,
                normal,
                outline: outer,
                holes,
                size,
                rectangular: crate::rect::rect_of(sketch).is_some(),
                polygon: crate::boxes::Polygon::of(sketch).map(|p| PolygonView { sides: p.sides, center: p.center, radius: p.radius, side_length: p.side_length(), box_width: p.box_width(), box_length: p.box_length() }),
                edges,
                stands_on: crate::attach::attachment_of(document, panel.id).map(|a| StandsOn { panel: a.to, edge: a.edge }),
                divides: crate::attach::span_of(document, panel.id).and_then(|span| {
                    let room = crate::attach::room_between(document, span.between, panel.id)?;
                    Some(Divides {
                        between: span.between,
                        across: room.across,
                        distance: room.face(span.at, material.thickness) - room.from,
                        room: room.to - room.from,
                        keeps_share: matches!(span.at, crate::model::Along::Share(_)),
                    })
                }),
                problem,
            })
        })
        .collect();
    Scene { panels, joints: built.joints.clone() }
}

/// How far a set of points spreads in x and in y.
fn extent(points: &[[f64; 2]]) -> [f64; 2] {
    [0, 1].map(|axis| {
        let values = points.iter().map(|p| p[axis]);
        let (low, high) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
        if high >= low { high - low } else { 0.0 }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{Edit, Item};
    use crate::sample;

    #[test]
    fn the_sample_panel_sits_on_the_ground_at_its_real_thickness() {
        for thickness in [0.8, 3.0, 6.35, 12.0] {
            let history = sample::one_panel(200.0, 120.0, thickness, 0.15).unwrap();
            let scene = scene(history.document());
            assert_eq!(scene.panels.len(), 1);
            let p = &scene.panels[0];
            assert_eq!(p.thickness, thickness);
            assert_eq!(p.origin, [0.0, 0.0, 0.0]);
            assert_eq!(p.normal, [0.0, 0.0, 1.0]);
            assert_eq!(p.outline, [[0.0, 0.0], [200.0, 0.0], [200.0, 120.0], [0.0, 120.0]]);
            assert_eq!(p.size, [200.0, 120.0]);
            assert!(p.rectangular);
            assert_eq!(p.edges.len(), 4);
            assert_eq!((p.edges[1].from, p.edges[1].to), ([200.0, 0.0], [200.0, 120.0]));
            assert!(p.holes.is_empty() && p.problem.is_none() && p.stands_on.is_none());
        }
    }

    #[test]
    fn a_panel_growing_the_other_way_starts_one_thickness_lower() {
        let mut history = sample::one_panel(200.0, 120.0, 3.0, 0.15).unwrap();
        let mut panel = history.document().panels[0].clone();
        panel.thickness_side = ThicknessSide::Negative;
        history.apply("Flip", Edit::Replace(Item::Panel(panel))).unwrap();
        let p = &scene(history.document()).panels[0];
        assert_eq!(p.origin, [0.0, 0.0, -3.0]);
        assert_eq!(p.normal, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_panel_with_an_open_outline_is_listed_with_its_problem() {
        let mut history = sample::one_panel(200.0, 120.0, 3.0, 0.15).unwrap();
        let mut sketch = history.document().sketches[0].clone();
        sketch.entities.pop();
        history.apply("Break outline", Edit::Replace(Item::Sketch(sketch))).unwrap();
        let p = &scene(history.document()).panels[0];
        assert!(p.outline.is_empty());
        assert_eq!(p.size, [0.0, 0.0]);
        assert!(!p.rectangular);
        assert_eq!(p.edges.len(), 3);
        assert!(p.problem.as_deref().is_some_and(|m| m.contains("open outline")));
    }
}
