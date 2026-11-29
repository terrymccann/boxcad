//! Snapping: while a panel is dragged, nudging it the last little way so
//! that it lines up with another panel, and saying what it lined up with.

use crate::id::PanelId;
use crate::joints::space_of;
use crate::model::Document;
use serde::Serialize;

/// How a moved panel lines up with another along one direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    /// A face of one against a face of the other.
    Touching,
    /// A face of each in the same plane.
    Flush,
    /// The middle of each in the same place.
    Centered,
    /// One material thickness in from the other's face: where a panel sits
    /// when a wall of the same material stands between them.
    Inset,
    /// An even share of the way across the space a divider stands in, such as
    /// one third. The snap's name is the share, as "1/3".
    Even,
}

/// One way a moved panel was snapped.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snap {
    /// 0, 1 or 2: along the world's X, Y or Z.
    pub axis: usize,
    pub alignment: Alignment,
    /// The panel it lines up with.
    pub panel: PanelId,
    pub name: String,
}

/// Adjust a move of `panel` by `by` so that along each of `axes` it lines up
/// with the nearest thing within `reach` millimeters, if anything is. Returns
/// the adjusted move and what it snapped to.
pub fn snap_move(
    document: &Document,
    panel: PanelId,
    by: [f64; 3],
    axes: &[usize],
    reach: f64,
) -> ([f64; 3], Vec<Snap>) {
    let Some((lo, hi)) = space_of(document, panel) else {
        return (by, Vec::new());
    };
    let thickness = document
        .panel(panel)
        .and_then(|p| document.material(p.material))
        .map_or(0.0, |m| m.thickness);
    let mut by = by;
    let mut snaps = Vec::new();
    for &k in axes {
        let (low, high) = (lo[k] + by[k], hi[k] + by[k]);
        let middle = (low + high) / 2.0;
        // The best so far: how far to nudge, and what that lines up with.
        let mut best: Option<(f64, Alignment, PanelId)> = None;
        for other in document.panels.iter().filter(|p| p.id != panel) {
            let Some((other_lo, other_hi)) = space_of(document, other.id) else {
                continue;
            };
            let (a, b) = (other_lo[k], other_hi[k]);
            // In order of preference when two are equally near.
            let candidates = [
                (b - low, Alignment::Touching),
                (a - high, Alignment::Touching),
                (a - low, Alignment::Flush),
                (b - high, Alignment::Flush),
                ((a + b) / 2.0 - middle, Alignment::Centered),
                (a + thickness - low, Alignment::Inset),
                (b - thickness - high, Alignment::Inset),
            ];
            for (nudge, alignment) in candidates {
                // Nearer wins; equally near, the plainer alignment wins.
                let better = |(n, a, _): (f64, Alignment, PanelId)| {
                    nudge.abs() < n.abs() - 1e-9
                        || ((nudge.abs() - n.abs()).abs() <= 1e-9 && (alignment as u8) < (a as u8))
                };
                if nudge.abs() <= reach && best.is_none_or(better) {
                    best = Some((nudge, alignment, other.id));
                }
            }
        }
        if let Some((nudge, alignment, other)) = best {
            by[k] += nudge;
            let name = document
                .panel(other)
                .map_or_else(String::new, |p| p.name.clone());
            snaps.push(Snap {
                axis: k,
                alignment,
                panel: other,
                name,
            });
        }
    }
    (by, snaps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boxes::{BoxShape, FloorFit};
    use crate::model::Plane;
    use crate::session::new_design;

    /// A 200 × 120 × 80 box in 3 mm material and a loose upright panel, 100 × 40, facing the front.
    fn bench() -> (crate::History, PanelId) {
        let mut design = new_design();
        design
            .add_box(BoxShape {
                a: [0.0, 0.0],
                b: [200.0, 120.0],
                height: 80.0,
                floor: FloorFit::Under,
                raised: 0.0,
            })
            .unwrap();
        design.end_stroke();
        // It fills x 300..400, y 47..50, z 0..40.
        let loose = design
            .add_panel_on(Plane::facing_front(50.0), [300.0, 0.0], [400.0, 40.0])
            .unwrap();
        design.end_stroke();
        (design, loose)
    }

    #[test]
    fn a_dragged_panel_snaps_to_the_nearest_face_within_reach() {
        let (design, loose) = bench();
        let doc = design.document();
        // Dragged left until its left end is 2 mm short of the box's right side at x = 200.
        let (by, snaps) = snap_move(doc, loose, [-98.0, 0.0, 0.0], &[0, 1], 3.0);
        assert_eq!(by, [-100.0, 0.0, 0.0]);
        assert_eq!(snaps.len(), 1);
        assert_eq!(
            (snaps[0].axis, snaps[0].alignment),
            (0, Alignment::Touching)
        );
        // Out of reach, nothing happens.
        let (by, snaps) = snap_move(doc, loose, [-90.0, 0.0, 0.0], &[0, 1], 3.0);
        assert_eq!((by, snaps.len()), ([-90.0, 0.0, 0.0], 0));
        // No axes, no snapping, as for a typed distance.
        assert_eq!(
            snap_move(doc, loose, [-98.0, 0.0, 0.0], &[], 3.0).0,
            [-98.0, 0.0, 0.0]
        );
    }

    #[test]
    fn it_can_sit_against_a_wall_flush_with_one_centered_or_a_thickness_in() {
        let (design, loose) = bench();
        let doc = design.document();
        let name = |snap: &Snap| snap.name.clone();
        // Its back face (y = 50) comes within reach of the back wall's inner face (y = 117).
        let (by, snaps) = snap_move(doc, loose, [0.0, 66.2, 0.0], &[1], 2.0);
        assert_eq!(by[1], 67.0);
        assert_eq!(
            (snaps[0].alignment, name(&snaps[0])),
            (Alignment::Touching, "Back wall".to_owned())
        );
        // Its front face (y = 47) comes level with the box's front (y = 0). That is flush with
        // the floor, and also puts its back face against the side walls' ends, which is plainer.
        let (by, snaps) = snap_move(doc, loose, [0.0, -46.5, 0.0], &[1], 2.0);
        assert_eq!(by[1], -47.0);
        assert_eq!(snaps[0].alignment, Alignment::Touching);
        // Its left end (x = 300) comes level with the box's left side (x = 0): flush, and nothing plainer.
        let (by, snaps) = snap_move(doc, loose, [-299.6, 0.0, 0.0], &[0], 1.0);
        assert_eq!((by[0], snaps[0].alignment), (-300.0, Alignment::Flush));
        // Its middle (y = 48.5) comes to the middle of the box (y = 60).
        let (by, snaps) = snap_move(doc, loose, [0.0, 11.0, 0.0], &[1], 2.0);
        assert_eq!(by[1], 11.5);
        assert_eq!(snaps[0].alignment, Alignment::Centered);
        // Both directions snap at once, each to its own target.
        let (by, snaps) = snap_move(doc, loose, [-296.5, 66.5, 0.0], &[0, 1], 2.0);
        assert_eq!(by, [-297.0, 67.0, 0.0]);
        assert_eq!(snaps.iter().map(|s| s.axis).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(
            name(&snaps[0]),
            "Left wall",
            "its left end meets the left wall's inner face at x = 3"
        );
    }

    #[test]
    fn with_no_wall_there_it_snaps_one_thickness_in_from_an_edge() {
        let mut design = new_design();
        design.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        design.end_stroke();
        let upright = Plane {
            origin: [0.0, 60.0, 3.0],
            ..Plane::facing_front(60.0)
        };
        let divider = design
            .add_panel_on(upright, [10.0, 0.0], [150.0, 40.0])
            .unwrap();
        design.end_stroke();
        // Its left end at x = 10 is dragged to within reach of x = 3: one thickness in from the floor's edge.
        let (by, snaps) = snap_move(design.document(), divider, [-6.4, 0.0, 0.0], &[0], 1.0);
        assert_eq!(by[0], -7.0);
        assert_eq!(
            (snaps[0].alignment, snaps[0].name.as_str()),
            (Alignment::Inset, "Panel 1")
        );
    }
}
