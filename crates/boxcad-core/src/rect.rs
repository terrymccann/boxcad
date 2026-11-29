//! Rectangles: recognising a sketch that is one, and reshaping it while every
//! side keeps its id, so anything attached to a side stays attached.

use crate::id::EntityId;
use crate::model::{Shape, Sketch};

/// Coordinates closer than this, in millimeters, count as equal.
const TOLERANCE: f64 = 1e-6;

/// An axis-aligned rectangle in a sketch plane's x and y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub min: [f64; 2],
    pub max: [f64; 2],
}

/// One side of a rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The side at the lowest x.
    MinX,
    MaxX,
    MinY,
    MaxY,
}

impl Rect {
    /// The rectangle with these two points at opposite corners.
    pub fn spanning(a: [f64; 2], b: [f64; 2]) -> Self {
        Rect {
            min: [a[0].min(b[0]), a[1].min(b[1])],
            max: [a[0].max(b[0]), a[1].max(b[1])],
        }
    }

    pub fn width(&self) -> f64 {
        self.max[0] - self.min[0]
    }

    pub fn length(&self) -> f64 {
        self.max[1] - self.min[1]
    }

    /// This rectangle with one side moved to a new x or y. The side stops
    /// `least` short of the opposite side rather than crossing it.
    pub fn with_side_at(mut self, side: Side, position: f64, least: f64) -> Self {
        match side {
            Side::MinX => self.min[0] = position.min(self.max[0] - least),
            Side::MaxX => self.max[0] = position.max(self.min[0] + least),
            Side::MinY => self.min[1] = position.min(self.max[1] - least),
            Side::MaxY => self.max[1] = position.max(self.min[1] + least),
        }
        self
    }
}

/// The rectangle a sketch draws, if it is exactly four lines forming one.
pub fn rect_of(sketch: &Sketch) -> Option<Rect> {
    if sketch.entities.len() != 4 {
        return None;
    }
    let mut points = Vec::with_capacity(8);
    for entity in &sketch.entities {
        let Shape::Line { from, to } = entity.shape else {
            return None;
        };
        let along_x = (from[1] - to[1]).abs() <= TOLERANCE;
        let along_y = (from[0] - to[0]).abs() <= TOLERANCE;
        if along_x == along_y {
            return None;
        }
        points.extend([from, to]);
    }
    let rect = points.iter().skip(1).fold(
        Rect {
            min: points[0],
            max: points[0],
        },
        |r, p| Rect {
            min: [r.min[0].min(p[0]), r.min[1].min(p[1])],
            max: [r.max[0].max(p[0]), r.max[1].max(p[1])],
        },
    );
    // Every end sits on a corner, and each of the four sides is drawn once.
    let on_corner = |p: &[f64; 2]| {
        [0, 1].iter().all(|&i| {
            (p[i] - rect.min[i]).abs() <= TOLERANCE || (p[i] - rect.max[i]).abs() <= TOLERANCE
        })
    };
    let mut sides: Vec<Side> = sketch
        .entities
        .iter()
        .filter_map(|e| side_of_shape(&e.shape, &rect))
        .collect();
    sides.sort_by_key(|s| *s as u8);
    sides.dedup();
    (points.iter().all(on_corner) && sides.len() == 4).then_some(rect)
}

/// Which side of a rectangular sketch an entity is.
pub fn side_of(sketch: &Sketch, entity: EntityId) -> Option<Side> {
    let rect = rect_of(sketch)?;
    let entity = sketch.entities.iter().find(|e| e.id == entity)?;
    side_of_shape(&entity.shape, &rect)
}

fn side_of_shape(shape: &Shape, rect: &Rect) -> Option<Side> {
    let Shape::Line { from, to } = shape else {
        return None;
    };
    let both = |axis: usize, value: f64| {
        (from[axis] - value).abs() <= TOLERANCE && (to[axis] - value).abs() <= TOLERANCE
    };
    if both(0, rect.min[0]) {
        Some(Side::MinX)
    } else if both(0, rect.max[0]) {
        Some(Side::MaxX)
    } else if both(1, rect.min[1]) {
        Some(Side::MinY)
    } else if both(1, rect.max[1]) {
        Some(Side::MaxY)
    } else {
        None
    }
}

/// A rectangular sketch redrawn as `to`. Each line keeps its id, its side and
/// the direction it was drawn in. Returns `None` if the sketch is not a rectangle.
pub fn reshaped(sketch: &Sketch, to: Rect) -> Option<Sketch> {
    let from = rect_of(sketch)?;
    let moved = |p: [f64; 2]| {
        [0, 1].map(|i| {
            if (p[i] - from.min[i]).abs() <= TOLERANCE {
                to.min[i]
            } else {
                to.max[i]
            }
        })
    };
    let mut sketch = sketch.clone();
    for entity in &mut sketch.entities {
        if let Shape::Line { from, to } = &mut entity.shape {
            *from = moved(*from);
            *to = moved(*to);
        }
    }
    Some(sketch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::SketchId;
    use crate::model::{Entity, Plane};

    fn rectangle(corner: [f64; 2], w: f64, d: f64) -> Sketch {
        let ids = [10, 11, 12, 13].map(EntityId);
        Sketch::rectangle(SketchId(1), "Test", Plane::ground(), corner, w, d, ids)
    }

    #[test]
    fn a_drawn_rectangle_is_recognised_at_any_size_and_place() {
        for (corner, w, d) in [
            ([0.0, 0.0], 200.0, 120.0),
            ([-55.5, 12.25], 0.5, 900.0),
            ([1e4, -1e4], 3.0, 3.0),
        ] {
            let r = rect_of(&rectangle(corner, w, d)).unwrap();
            assert!((r.width() - w).abs() < 1e-9 && (r.length() - d).abs() < 1e-9);
            assert_eq!(r.min, corner);
        }
    }

    #[test]
    fn other_shapes_are_not_rectangles() {
        let mut slanted = rectangle([0.0, 0.0], 50.0, 30.0);
        slanted.entities[1].shape = Shape::Line {
            from: [50.0, 0.0],
            to: [60.0, 30.0],
        };
        assert_eq!(rect_of(&slanted), None);

        let mut open = rectangle([0.0, 0.0], 50.0, 30.0);
        open.entities.pop();
        assert_eq!(rect_of(&open), None);

        let mut doubled = rectangle([0.0, 0.0], 50.0, 30.0);
        doubled.entities[3].shape = doubled.entities[1].shape.clone();
        assert_eq!(rect_of(&doubled), None);

        let mut round = rectangle([0.0, 0.0], 50.0, 30.0);
        round.entities.push(Entity {
            id: EntityId(14),
            shape: Shape::Circle {
                center: [5.0, 5.0],
                radius: 1.0,
            },
        });
        assert_eq!(rect_of(&round), None);
    }

    #[test]
    fn reshaping_keeps_each_side_its_id_and_direction() {
        let before = rectangle([0.0, 0.0], 200.0, 120.0);
        let after = reshaped(
            &before,
            Rect {
                min: [-10.0, 5.0],
                max: [40.0, 25.0],
            },
        )
        .unwrap();
        assert_eq!(
            rect_of(&after),
            Some(Rect {
                min: [-10.0, 5.0],
                max: [40.0, 25.0]
            })
        );
        for (old, new) in before.entities.iter().zip(&after.entities) {
            assert_eq!(old.id, new.id);
            assert_eq!(side_of(&before, old.id), side_of(&after, new.id));
        }
        // Still drawn counter-clockwise, end to end.
        assert_eq!(
            after.entities[0].shape,
            Shape::Line {
                from: [-10.0, 5.0],
                to: [40.0, 5.0]
            }
        );
        assert_eq!(
            after.entities[2].shape,
            Shape::Line {
                from: [40.0, 25.0],
                to: [-10.0, 25.0]
            }
        );
    }

    #[test]
    fn the_four_sides_are_told_apart() {
        let s = rectangle([0.0, 0.0], 200.0, 120.0);
        let sides: Vec<Side> = s
            .entities
            .iter()
            .map(|e| side_of(&s, e.id).unwrap())
            .collect();
        assert_eq!(sides, [Side::MinY, Side::MaxX, Side::MaxY, Side::MinX]);
        assert_eq!(side_of(&s, EntityId(99)), None);
    }

    #[test]
    fn a_moved_side_stops_short_of_the_opposite_side() {
        let r = Rect {
            min: [0.0, 0.0],
            max: [200.0, 120.0],
        };
        assert_eq!(r.with_side_at(Side::MaxX, 250.0, 1.0).max[0], 250.0);
        assert_eq!(r.with_side_at(Side::MaxX, -40.0, 1.0).max[0], 1.0);
        assert_eq!(r.with_side_at(Side::MinX, 500.0, 1.0).min[0], 199.0);
        assert_eq!(r.with_side_at(Side::MinY, 60.0, 1.0).min[1], 60.0);
        assert_eq!(r.with_side_at(Side::MaxY, -5.0, 1.0).max[1], 1.0);
    }
}
