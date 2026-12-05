//! An open box: a floor and four walls, worked out from the box's outside
//! size. The Box tool makes these five as ordinary panels. For now the panels
//! meet in plain butt joints: nothing overlaps and nothing interlocks.
//!
//! Every panel's sketch plane is a face of the box's outside, so a wall's
//! outline is drawn in outside measurements and its thickness grows inward.

use crate::model::{Plane, ThicknessSide};
use crate::rect::Rect;
use serde::{Deserialize, Serialize};

/// How the floor meets the walls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FloorFit {
    /// The walls stand on the floor, which is as big as the box's outside.
    /// The floor's edge shows all the way round.
    #[default]
    Under,
    /// The floor sits between the walls, which reach the ground and hide its edge.
    Inside,
}

/// An open box by its outside measurements, standing on the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxShape {
    /// Opposite corners of the outside, on the ground.
    pub a: [f64; 2],
    pub b: [f64; 2],
    /// Box height: from the ground to the top of the walls.
    pub height: f64,
    pub floor: FloorFit,
    /// How far a floor that sits inside the walls is lifted off the ground.
    pub raised: f64,
}

/// Why a box cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum BoxError {
    #[error("Box {0} must be more than twice the material thickness")]
    TooNarrow(&'static str),
    #[error("Box height must be more than the material thickness")]
    TooLow,
    #[error("The floor cannot be raised that far in a box this high")]
    RaisedTooFar,
    #[error("A polygon box has from {FEWEST_SIDES} to {MOST_SIDES} sides")]
    Sides,
    #[error("A polygon box's size must be greater than zero")]
    NoSize,
}

/// The fewest and most sides a polygon box can have. Finger joints are cut
/// for the corners of exactly these: 60 degrees to 150.
pub const FEWEST_SIDES: u32 = 3;
pub const MOST_SIDES: u32 = 12;

/// One of the sizes that fix how big a polygon box's floor is. All are
/// outside sizes in millimeters, and each one sets the others.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolygonSize {
    /// How far each corner is from the centre.
    Radius(f64),
    /// How long each side is.
    SideLength(f64),
    /// How far the box reaches from left to right.
    BoxWidth(f64),
    /// How far it reaches from its front side straight across to the back:
    /// to the opposite side if it has an even number of sides, and to the
    /// opposite corner if the number is odd.
    BoxLength(f64),
}

/// The floor of a polygon box: equal sides, one of them along the front.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Polygon {
    pub sides: u32,
    /// Its centre, in the world's x and y.
    pub center: [f64; 2],
    /// How far each corner is from the centre.
    pub radius: f64,
}

impl Polygon {
    /// A polygon of `sides` sides about `center`, as big as `size` says.
    pub fn sized(sides: u32, center: [f64; 2], size: PolygonSize) -> Result<Polygon, BoxError> {
        if !(FEWEST_SIDES..=MOST_SIDES).contains(&sides) {
            return Err(BoxError::Sides);
        }
        let unit = Polygon { sides, center: [0.0, 0.0], radius: 1.0 };
        let radius = match size {
            PolygonSize::Radius(radius) => radius,
            PolygonSize::SideLength(length) => length / unit.side_length(),
            PolygonSize::BoxWidth(width) => width / unit.box_width(),
            PolygonSize::BoxLength(length) => length / unit.box_length(),
        };
        if !(radius.is_finite() && radius > 0.0 && center.iter().all(|v| v.is_finite())) {
            return Err(BoxError::NoSize);
        }
        Ok(Polygon { sides, center, radius })
    }

    /// Its corners, counter-clockwise from the left end of the front side.
    pub fn corners(&self) -> Vec<[f64; 2]> {
        let n = f64::from(self.sides);
        (0..self.sides)
            .map(|k| {
                let turn = (360.0 * f64::from(k) / n - 90.0 - 180.0 / n).to_radians();
                [self.center[0] + self.radius * turn.cos(), self.center[1] + self.radius * turn.sin()]
            })
            .collect()
    }

    pub fn side_length(&self) -> f64 {
        2.0 * self.radius * (std::f64::consts::PI / f64::from(self.sides)).sin()
    }

    /// How far it reaches along the world's x (0) or y (1).
    fn reach(&self, axis: usize) -> f64 {
        let corners = self.corners();
        let along = corners.iter().map(|c| c[axis]);
        along.clone().fold(f64::NEG_INFINITY, f64::max) - along.fold(f64::INFINITY, f64::min)
    }

    pub fn box_width(&self) -> f64 {
        self.reach(0)
    }

    pub fn box_length(&self) -> f64 {
        self.reach(1)
    }

    /// The polygon a floor's outline is, if it is one: straight sides only,
    /// all equal, every corner as far from the middle, and one side along the front.
    pub fn of(sketch: &crate::model::Sketch) -> Option<Polygon> {
        let level = Plane { origin: sketch.plane.origin, ..Plane::ground() };
        let traced = crate::outline::traced(sketch).ok()?;
        let count = traced.outer.len();
        if sketch.plane != level || !traced.holes.is_empty() || sketch.entities.len() != count || traced.outer.iter().any(|c| c.edge.is_none()) {
            return None;
        }
        let sides = u32::try_from(count).ok().filter(|n| (FEWEST_SIDES..=MOST_SIDES).contains(n))?;
        let middle = [0, 1].map(|k| traced.outer.iter().map(|c| c.at[k]).sum::<f64>() / count as f64);
        let radius = (traced.outer[0].at[0] - middle[0]).hypot(traced.outer[0].at[1] - middle[1]);
        let found = Polygon { sides, center: [middle[0] + sketch.plane.origin[0], middle[1] + sketch.plane.origin[1]], radius };
        // The same corners as a polygon drawn afresh, whichever one the outline starts from.
        let fresh = Polygon { center: middle, ..found }.corners();
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-6 * radius.max(1.0);
        (0..count).any(|shift| (0..count).all(|k| near(traced.outer[(k + shift) % count].at, fresh[k]))).then_some(found)
    }
}

/// One panel of a box: where its outline is drawn and which way it thickens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    pub name: &'static str,
    pub plane: Plane,
    pub rect: Rect,
    pub side: ThicknessSide,
}

/// The five panels of a box made from material `thickness` thick, in the
/// order floor, front wall, back wall, left wall, right wall. The front and
/// back walls run the box's full width; the left and right walls fit between them.
pub fn parts(shape: &BoxShape, thickness: f64) -> Result<[Part; 5], BoxError> {
    let t = thickness;
    let outside = Rect::spanning(shape.a, shape.b);
    let ([x0, y0], [x1, y1]) = (outside.min, outside.max);
    let h = shape.height;
    let real = [x0, y0, x1, y1, h, shape.raised].iter().all(|v| v.is_finite());
    if !real || outside.width() <= 2.0 * t {
        return Err(BoxError::TooNarrow("width"));
    }
    if outside.length() <= 2.0 * t {
        return Err(BoxError::TooNarrow("length"));
    }
    if h <= t {
        return Err(BoxError::TooLow);
    }
    // Where the walls start, and the floor's outline and level.
    let (wall_foot, floor_rect, floor_level) = match shape.floor {
        FloorFit::Under => (t, outside, 0.0),
        FloorFit::Inside => {
            if shape.raised < 0.0 || shape.raised + t >= h {
                return Err(BoxError::RaisedTooFar);
            }
            (0.0, Rect { min: [x0 + t, y0 + t], max: [x1 - t, y1 - t] }, shape.raised)
        }
    };
    let ground = Plane { origin: [0.0, 0.0, floor_level], ..Plane::ground() };
    let across = Rect { min: [x0, wall_foot], max: [x1, h] };
    let between = Rect { min: [y0 + t, wall_foot], max: [y1 - t, h] };
    // A front-facing plane's normal points to the front and a side-facing
    // plane's to the right, so each wall thickens whichever way is inward.
    use ThicknessSide::{Negative, Positive};
    Ok([
        Part { name: "Floor", plane: ground, rect: floor_rect, side: Positive },
        Part { name: "Front wall", plane: Plane::facing_front(y0), rect: across, side: Negative },
        Part { name: "Back wall", plane: Plane::facing_front(y1), rect: across, side: Positive },
        Part { name: "Left wall", plane: Plane::facing_side(x0), rect: between, side: Positive },
        Part { name: "Right wall", plane: Plane::facing_side(x1), rect: between, side: Negative },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_polygon_is_sized_by_its_side_its_width_or_its_length_and_each_gives_the_others() {
        // A hexagon with 60 mm sides: 120 mm corner to corner, 103.92 mm across its flats.
        let hexagon = Polygon::sized(6, [0.0, 0.0], PolygonSize::SideLength(60.0)).unwrap();
        assert!((hexagon.radius - 60.0).abs() < 1e-12 && (hexagon.box_width() - 120.0).abs() < 1e-9);
        assert!((hexagon.box_length() - 60.0 * 3f64.sqrt()).abs() < 1e-9);
        // A triangle's length runs from its front side to its back corner.
        let triangle = Polygon::sized(3, [0.0, 0.0], PolygonSize::SideLength(100.0)).unwrap();
        assert!((triangle.box_length() - 100.0 * 3f64.sqrt() / 2.0).abs() < 1e-9 && (triangle.box_width() - 100.0).abs() < 1e-9);
        for sides in FEWEST_SIDES..=MOST_SIDES {
            let drawn = Polygon::sized(sides, [40.0, -15.0], PolygonSize::Radius(75.0)).unwrap();
            // One side lies along the front: its two lowest corners are level.
            let mut heights: Vec<f64> = drawn.corners().iter().map(|c| c[1]).collect();
            heights.sort_by(f64::total_cmp);
            assert!((heights[0] - heights[1]).abs() < 1e-9 && heights[2] - heights[1] > 1.0, "{sides} sides");
            // Each size gives back the same polygon.
            for size in [PolygonSize::SideLength(drawn.side_length()), PolygonSize::BoxWidth(drawn.box_width()), PolygonSize::BoxLength(drawn.box_length())] {
                let again = Polygon::sized(sides, drawn.center, size).unwrap();
                assert!((again.radius - 75.0).abs() < 1e-9, "{sides} sides by {size:?}");
            }
        }
        assert_eq!(Polygon::sized(2, [0.0, 0.0], PolygonSize::Radius(50.0)).unwrap_err().to_string(), "A polygon box has from 3 to 12 sides");
        assert_eq!(Polygon::sized(13, [0.0, 0.0], PolygonSize::Radius(50.0)).unwrap_err().to_string(), "A polygon box has from 3 to 12 sides");
        assert_eq!(Polygon::sized(6, [0.0, 0.0], PolygonSize::BoxWidth(0.0)).unwrap_err().to_string(), "A polygon box's size must be greater than zero");
        assert!(Polygon::sized(6, [0.0, 0.0], PolygonSize::SideLength(f64::NAN)).is_err());
    }

    /// The space a part fills: its lowest and highest corners.
    fn solid(part: &Part, t: f64) -> ([f64; 3], [f64; 3]) {
        let n = part.plane.normal();
        let depth = match part.side {
            ThicknessSide::Positive => t,
            ThicknessSide::Negative => -t,
        };
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for (u, v, w) in [(0, 0, 0.0), (1, 0, 0.0), (0, 1, 0.0), (1, 1, 0.0), (0, 0, depth), (1, 1, depth)] {
            let (px, py) = (if u == 0 { part.rect.min[0] } else { part.rect.max[0] }, if v == 0 { part.rect.min[1] } else { part.rect.max[1] });
            for i in 0..3 {
                let c = part.plane.origin[i] + part.plane.x_axis[i] * px + part.plane.y_axis[i] * py + n[i] * w;
                lo[i] = lo[i].min(c);
                hi[i] = hi[i].max(c);
            }
        }
        (lo, hi)
    }

    fn volume((lo, hi): ([f64; 3], [f64; 3])) -> f64 {
        (0..3).map(|i| hi[i] - lo[i]).product()
    }

    #[test]
    fn the_five_panels_fill_the_box_shell_exactly_without_overlapping() {
        for floor in [FloorFit::Under, FloorFit::Inside] {
            for t in [1.5, 3.0, 6.35, 12.0] {
                for (w, l, h) in [(200.0, 120.0, 80.0), (30.0, 28.0, 14.0), (590.0, 390.0, 300.0), (50.8, 101.6, 25.4)] {
                    let shape = BoxShape { a: [10.0, -20.0], b: [10.0 + w, -20.0 + l], height: h, floor, raised: 0.0 };
                    let solids = parts(&shape, t).unwrap().map(|p| solid(&p, t));
                    // Together they reach exactly the outside size.
                    let lo = [0, 1, 2].map(|i| solids.iter().map(|s| s.0[i]).fold(f64::INFINITY, f64::min));
                    let hi = [0, 1, 2].map(|i| solids.iter().map(|s| s.1[i]).fold(f64::NEG_INFINITY, f64::max));
                    assert_eq!((lo, hi), ([10.0, -20.0, 0.0], [10.0 + w, -20.0 + l, h]), "{floor:?} {t} {w}×{l}×{h}");
                    // No two share any space.
                    for (i, a) in solids.iter().enumerate() {
                        for b in &solids[i + 1..] {
                            let apart = (0..3).any(|k| a.1[k] <= b.0[k] + 1e-9 || b.1[k] <= a.0[k] + 1e-9);
                            assert!(apart, "{floor:?} {t} {w}×{l}×{h}: two panels overlap");
                        }
                    }
                    // And nothing is missing: their volume is the shell's.
                    let shell = w * l * h - (w - 2.0 * t) * (l - 2.0 * t) * (h - t);
                    let total: f64 = solids.iter().map(|s| volume(*s)).sum();
                    assert!((total - shell).abs() < 1e-6 * shell, "{floor:?} {t} {w}×{l}×{h}: {total} vs {shell}");
                }
            }
        }
    }

    #[test]
    fn walls_stand_on_the_floor_or_the_floor_sits_between_them() {
        let shape = |floor, raised| BoxShape { a: [0.0, 0.0], b: [200.0, 120.0], height: 80.0, floor, raised };
        let under = parts(&shape(FloorFit::Under, 0.0), 3.0).unwrap();
        assert_eq!(under[0].rect, Rect { min: [0.0, 0.0], max: [200.0, 120.0] });
        assert_eq!(under[1].rect, Rect { min: [0.0, 3.0], max: [200.0, 80.0] });
        assert_eq!(under[3].rect, Rect { min: [3.0, 3.0], max: [117.0, 80.0] });

        let inside = parts(&shape(FloorFit::Inside, 6.0), 3.0).unwrap();
        assert_eq!(inside[0].rect, Rect { min: [3.0, 3.0], max: [197.0, 117.0] });
        assert_eq!(inside[0].plane.origin, [0.0, 0.0, 6.0]);
        assert_eq!(inside[1].rect, Rect { min: [0.0, 0.0], max: [200.0, 80.0] });
        assert_eq!(inside[4].rect, Rect { min: [3.0, 0.0], max: [117.0, 80.0] });
        // Every wall's outline is drawn on the outside face.
        assert_eq!(inside.map(|p| p.name), ["Floor", "Front wall", "Back wall", "Left wall", "Right wall"]);
        assert_eq!((inside[1].plane.origin[1], inside[2].plane.origin[1]), (0.0, 120.0));
        assert_eq!((inside[3].plane.origin[0], inside[4].plane.origin[0]), (0.0, 200.0));
    }

    #[test]
    fn a_box_too_small_for_its_material_is_refused_plainly() {
        let shape = |w: f64, l: f64, h: f64, floor, raised| BoxShape { a: [0.0, 0.0], b: [w, l], height: h, floor, raised };
        let say = |s: BoxShape| parts(&s, 3.0).unwrap_err().to_string();
        assert_eq!(say(shape(6.0, 50.0, 40.0, FloorFit::Under, 0.0)), "Box width must be more than twice the material thickness");
        assert_eq!(say(shape(50.0, 5.0, 40.0, FloorFit::Under, 0.0)), "Box length must be more than twice the material thickness");
        assert_eq!(say(shape(50.0, 50.0, 3.0, FloorFit::Under, 0.0)), "Box height must be more than the material thickness");
        assert_eq!(say(shape(f64::NAN, 50.0, 40.0, FloorFit::Under, 0.0)), "Box width must be more than twice the material thickness");
        assert_eq!(say(shape(50.0, 50.0, 40.0, FloorFit::Inside, 37.0)), "The floor cannot be raised that far in a box this high");
        assert_eq!(say(shape(50.0, 50.0, 40.0, FloorFit::Inside, -1.0)), "The floor cannot be raised that far in a box this high");
        assert!(parts(&shape(6.1, 6.1, 3.1, FloorFit::Under, 0.0), 3.0).is_ok());
        // A box dragged out backward is the same box.
        let back = BoxShape { a: [200.0, 120.0], b: [0.0, 0.0], height: 80.0, floor: FloorFit::Under, raised: 0.0 };
        assert_eq!(parts(&back, 3.0), parts(&shape(200.0, 120.0, 80.0, FloorFit::Under, 0.0), 3.0));
    }
}
