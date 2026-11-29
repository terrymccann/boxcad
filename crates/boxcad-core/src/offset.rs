//! Kerf compensation. A laser burns away a strip of material as wide as its
//! kerf, centred on the line it follows, so a part cut on its drawn outline
//! comes out half a kerf small on every side. Growing the outline by half the
//! kerf first makes the cut part the drawn size.

use crate::outline::signed_area;
use cavalier_contours::polyline::{PlineSource, PlineSourceMut, Polyline};
use cavalier_contours::shape_algorithms::{Shape, ShapeOffsetOptions};

/// How far a flattened curve may stray from the true one, in millimeters.
const ARC_TOLERANCE: f64 = 0.01;

/// A flat piece of material: an outside edge and any holes in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    /// Counter-clockwise, without a repeated closing point.
    pub outer: Vec<[f64; 2]>,
    /// Each clockwise.
    pub holes: Vec<Vec<[f64; 2]>>,
}

impl Region {
    /// The area of material: the outside edge's, less the holes'.
    pub fn area(&self) -> f64 {
        signed_area(&self.outer) + self.holes.iter().map(|h| signed_area(h)).sum::<f64>()
    }

    /// The total length of every edge.
    pub fn perimeter(&self) -> f64 {
        std::iter::once(&self.outer)
            .chain(&self.holes)
            .map(|l| length(l))
            .sum()
    }

    /// The lowest and highest x and y the outside edge reaches.
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        self.outer.iter().fold(
            ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
            |(lo, hi), p| {
                (
                    [lo[0].min(p[0]), lo[1].min(p[1])],
                    [hi[0].max(p[0]), hi[1].max(p[1])],
                )
            },
        )
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum OffsetError {
    #[error("the outline could not be adjusted for kerf")]
    Failed,
}

/// The path a laser should follow so that the piece it leaves is `region`:
/// the outside edge moved out, and each hole's edge moved in, by half the kerf.
/// A hole narrower than the kerf closes up and is left out.
pub fn compensate_kerf(region: &Region, kerf: f64) -> Result<Region, OffsetError> {
    grow(region, kerf / 2.0)
}

/// Grow a region's material by `distance` on every edge. Corners that point
/// outward become arcs, as the middle of a round beam going round a corner does.
pub fn grow(region: &Region, distance: f64) -> Result<Region, OffsetError> {
    if distance == 0.0 {
        return Ok(region.clone());
    }
    if !(distance.is_finite() && distance > 0.0) || region.outer.len() < 3 {
        return Err(OffsetError::Failed);
    }
    // The library can panic on rare inputs. A failed offset is reported, never
    // passed on as an outline.
    let grown = std::panic::catch_unwind(|| offset(region, distance))
        .map_err(|_| OffsetError::Failed)??;
    if sound(region, &grown, distance) {
        Ok(grown)
    } else {
        Err(OffsetError::Failed)
    }
}

fn offset(region: &Region, distance: f64) -> Result<Region, OffsetError> {
    let loops = std::iter::once(&region.outer)
        .chain(&region.holes)
        .map(|points| {
            let mut line = Polyline::new_closed();
            for p in points {
                line.add(p[0], p[1], 0.0);
            }
            line
        });
    // The library measures offsets toward the inside of a counter-clockwise
    // loop, so growing the material is a negative offset.
    let result =
        Shape::from_plines(loops).parallel_offset(-distance, &ShapeOffsetOptions::default());
    let [outer] = result.ccw_plines.as_slice() else {
        // Growing one piece gives one piece.
        return Err(OffsetError::Failed);
    };
    Ok(Region {
        outer: flatten(&outer.polyline),
        holes: result
            .cw_plines
            .iter()
            .map(|hole| flatten(&hole.polyline))
            .collect(),
    })
}

/// Whether `grown` is believable as `original` grown by `distance`. An offset
/// can come back with the right area and the wrong shape, so this checks the
/// shape as well: its extent, its direction, and that no edge doubles back.
fn sound(original: &Region, grown: &Region, distance: f64) -> bool {
    let slack = 1e-6;
    let loops_ok = grown.outer.len() >= 3
        && signed_area(&grown.outer) > 0.0
        && grown.holes.len() <= original.holes.len()
        && grown
            .holes
            .iter()
            .all(|h| h.len() >= 3 && signed_area(h) < 0.0)
        && std::iter::once(&grown.outer)
            .chain(&grown.holes)
            .all(|l| !doubles_back(l));

    // Every side of the outside edge moves out by exactly the distance.
    let (lo, hi) = original.bounds();
    let (glo, ghi) = grown.bounds();
    let extent_ok = (0..2).all(|i| {
        ((lo[i] - glo[i]) - distance).abs() < ARC_TOLERANCE + slack
            && ((ghi[i] - hi[i]) - distance).abs() < ARC_TOLERANCE + slack
    });

    // Material is only ever added: at most a strip along every edge, plus the
    // rounded corners.
    let (before, after) = (original.area(), grown.area());
    let most = original.perimeter() * distance
        + std::f64::consts::PI * distance * distance * (1 + original.holes.len()) as f64;
    let area_ok = after >= before - slack && after <= before + most + slack * before.max(1.0);

    loops_ok && extent_ok && area_ok
}

/// True if a loop runs out along a line and straight back along it. No real
/// outline does, and a laser following one would cut a slot into the part.
fn doubles_back(points: &[[f64; 2]]) -> bool {
    let n = points.len();
    (0..n).any(|i| {
        let (a, b, c) = (points[i], points[(i + 1) % n], points[(i + 2) % n]);
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
        let reversed = u[0] * v[0] + u[1] * v[1] < 0.0;
        let parallel = (u[0] * v[1] - u[1] * v[0]).abs() < 1e-3 * lu * lv;
        lu >= 0.5 && lv >= 0.5 && reversed && parallel
    })
}

fn length(points: &[[f64; 2]]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            (points[(i + 1) % n][0] - points[i][0]).hypot(points[(i + 1) % n][1] - points[i][1])
        })
        .sum()
}

/// A closed line with arcs, as points close enough together to stand for it.
fn flatten(line: &Polyline<f64>) -> Vec<[f64; 2]> {
    let n = line.vertex_count();
    let mut points = Vec::with_capacity(n);
    for i in 0..n {
        let (from, to) = (line.at(i), line.at((i + 1) % n));
        points.push([from.x, from.y]);
        // A vertex's bulge is the tangent of a quarter of the angle its arc turns through.
        let turn = 4.0 * from.bulge.atan();
        let chord = (to.x - from.x).hypot(to.y - from.y);
        if turn.abs() < 1e-9 || chord < 1e-12 {
            continue;
        }
        let radius = chord / (2.0 * (turn / 2.0).sin().abs());
        // The center lies on the chord's perpendicular, to the left for a
        // counter-clockwise arc.
        let to_center = radius * (turn / 2.0).cos() * turn.signum();
        let center = [
            (from.x + to.x) / 2.0 - (to.y - from.y) / chord * to_center,
            (from.y + to.y) / 2.0 + (to.x - from.x) / chord * to_center,
        ];
        let widest = 2.0 * (1.0 - (ARC_TOLERANCE / radius).min(1.0)).acos();
        let steps = (turn.abs() / widest.max(1e-3)).ceil().max(1.0) as usize;
        let start = (from.y - center[1]).atan2(from.x - center[0]);
        for k in 1..steps {
            let angle = start + turn * k as f64 / steps as f64;
            points.push([
                center[0] + radius * angle.cos(),
                center[1] + radius * angle.sin(),
            ]);
        }
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(w: f64, d: f64) -> Region {
        Region {
            outer: vec![[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]],
            holes: vec![],
        }
    }

    fn size(region: &Region) -> [f64; 2] {
        let (lo, hi) = region.bounds();
        [hi[0] - lo[0], hi[1] - lo[1]]
    }

    #[test]
    fn a_rectangle_grows_by_the_kerf_across_a_sweep_of_sizes() {
        for w in [1.0, 5.0, 20.0, 200.0, 333.3, 1200.0] {
            for d in [1.0, 12.7, 120.0, 600.0] {
                for kerf in [0.05, 0.1, 0.15, 0.2, 0.35, 0.5] {
                    let cut = compensate_kerf(&rectangle(w, d), kerf).unwrap();
                    let [cw, cd] = size(&cut);
                    assert!(
                        (cw - (w + kerf)).abs() < 1e-9,
                        "{w} × {d}, kerf {kerf}: width {cw}"
                    );
                    assert!(
                        (cd - (d + kerf)).abs() < 1e-9,
                        "{w} × {d}, kerf {kerf}: length {cd}"
                    );
                    // Straight sides plus four rounded corners of radius kerf / 2.
                    let r = kerf / 2.0;
                    let exact = w * d + 2.0 * r * (w + d) + std::f64::consts::PI * r * r;
                    assert!((cut.area() - exact).abs() < 4.0 * r * ARC_TOLERANCE + 1e-9);
                    assert!(cut.holes.is_empty());
                }
            }
        }
    }

    #[test]
    fn every_point_of_the_cut_path_is_half_a_kerf_from_the_part() {
        let (w, d, kerf) = (80.0, 50.0, 0.2);
        let cut = compensate_kerf(&rectangle(w, d), kerf).unwrap();
        for p in &cut.outer {
            // Distance from the point to the rectangle.
            let dx = (-p[0]).max(p[0] - w).max(0.0);
            let dy = (-p[1]).max(p[1] - d).max(0.0);
            assert!((dx.hypot(dy) - kerf / 2.0).abs() < 1e-9, "{p:?}");
        }
    }

    #[test]
    fn a_hole_is_cut_smaller_so_it_comes_out_the_drawn_size() {
        let mut part = rectangle(100.0, 60.0);
        part.holes
            .push(vec![[40.0, 20.0], [40.0, 40.0], [60.0, 40.0], [60.0, 20.0]]);
        let cut = compensate_kerf(&part, 0.2).unwrap();
        assert_eq!(cut.holes.len(), 1);
        let hole = Region {
            outer: cut.holes[0].iter().rev().copied().collect(),
            holes: vec![],
        };
        let [hw, hd] = size(&hole);
        assert!(
            (hw - 19.8).abs() < 1e-9 && (hd - 19.8).abs() < 1e-9,
            "{hw} × {hd}"
        );
        assert!(signed_area(&cut.holes[0]) < 0.0, "holes stay clockwise");
    }

    #[test]
    fn a_hole_narrower_than_the_kerf_closes_up() {
        let mut part = rectangle(100.0, 60.0);
        part.holes
            .push(vec![[50.0, 20.0], [50.0, 40.0], [50.1, 40.0], [50.1, 20.0]]);
        let cut = compensate_kerf(&part, 0.2).unwrap();
        assert!(cut.holes.is_empty());
    }

    #[test]
    fn no_kerf_changes_nothing_and_a_bad_kerf_is_refused() {
        let part = rectangle(100.0, 60.0);
        assert_eq!(compensate_kerf(&part, 0.0).unwrap(), part);
        assert_eq!(compensate_kerf(&part, -0.2), Err(OffsetError::Failed));
        assert_eq!(compensate_kerf(&part, f64::NAN), Err(OffsetError::Failed));
        let nothing = Region {
            outer: vec![],
            holes: vec![],
        };
        assert_eq!(compensate_kerf(&nothing, 0.2), Err(OffsetError::Failed));
    }

    #[test]
    fn a_wrong_shape_with_the_right_area_is_caught() {
        let part = rectangle(100.0, 60.0);
        let good = grow(&part, 0.1).unwrap();
        assert!(sound(&part, &good, 0.1));

        // A zero-width spike across the piece adds no area.
        let mut spiked = good.clone();
        let n = spiked.outer.len();
        let bottom = (0..n)
            .find(|&i| {
                let (a, b) = (spiked.outer[i], spiked.outer[(i + 1) % n]);
                (a[1] + 0.1).abs() < 1e-9 && (b[1] + 0.1).abs() < 1e-9 && (b[0] - a[0]).abs() > 50.0
            })
            .expect("the bottom edge");
        spiked.outer.splice(
            bottom + 1..bottom + 1,
            [[50.0, -0.1], [50.0, 30.0], [50.0, -0.1]],
        );
        assert!((spiked.area() - good.area()).abs() < 1e-6);
        assert!(!sound(&part, &spiked, 0.1));

        // The same shape in the wrong place.
        let mut shifted = good.clone();
        shifted.outer.iter_mut().for_each(|p| p[0] += 0.3);
        assert!(!sound(&part, &shifted, 0.1));

        // Turned inside out, or not grown at all.
        let mut reversed = good.clone();
        reversed.outer.reverse();
        assert!(!sound(&part, &reversed, 0.1));
        assert!(!sound(&part, &part, 0.1));
    }
}
