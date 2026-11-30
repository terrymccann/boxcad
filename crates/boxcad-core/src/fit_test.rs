//! The fit test: a strip of slots and a small key, cut once per material to
//! find the laser's kerf in it and the room a snug joint needs.
//!
//! The strip is cut exactly as drawn, with no kerf adjustment, because the
//! kerf is what it measures. It has two rows of slots, each running from
//! tightest at the end with the cut-off corner to loosest at the other.
//!
//! - The kerf row takes the key's tab across its width. The tab is drawn
//!   [`TAB`] wide and comes out one kerf narrower; a slot drawn `w` wide comes
//!   out one kerf wider. The tab first goes into the slot drawn two kerfs
//!   narrower than the tab, so the first slot it enters gives the kerf.
//! - The thickness row takes the same tab through its thickness. A slot drawn
//!   `e` wider than the material's typed thickness comes out `e` plus one kerf
//!   wider, and that is the room the first slot the tab enters gives a joint.

use crate::flat::{FlatPart, FlatSheet};
use crate::id::PanelId;
use crate::model::{FIT_STEP, MOST_CLEARANCE, Material};
use crate::rect::Rect;
use serde::Serialize;

/// How wide the key's tab is drawn, in millimeters.
pub const TAB: f64 = 10.0;
/// How many slots the kerf row has: kerfs from 0.4 mm down to none.
pub const KERF_SLOTS: u32 = 9;
/// How many slots the thickness row has: drawn from 0.4 mm under the typed
/// thickness to 0.2 mm over it.
pub const THICKNESS_SLOTS: u32 = 13;
/// How much narrower than the typed thickness the tightest thickness slot is drawn.
const TIGHTEST: f64 = 0.4;

const MARGIN: f64 = 6.0;
const GAP: f64 = 5.0;
/// How long a thickness slot is: room for the tab's width with play.
const SLOT_LENGTH: f64 = TAB + 2.0;
/// The corner cut off the strip at its tight end.
const CORNER: f64 = 5.0;
/// The small notches in the strip's long edges that mark every fifth slot.
const MARK: f64 = 1.5;

/// The kerf the `slot`th slot of the kerf row stands for, counting from 1 at
/// the tight end.
pub fn kerf_of(slot: u32) -> Option<f64> {
    (1..=KERF_SLOTS).contains(&slot).then(|| FIT_STEP * f64::from(KERF_SLOTS - slot))
}

/// The room a snug joint needs if the `slot`th slot of the thickness row is
/// the first the tab goes into, for a laser with this kerf.
pub fn snug_of(slot: u32, kerf: f64) -> Option<f64> {
    let drawn_over = (1..=THICKNESS_SLOTS).contains(&slot).then(|| FIT_STEP * f64::from(slot - 1) - TIGHTEST)?;
    // Rounded to the hundredth of a millimeter the steps are made of.
    let room = ((drawn_over + kerf) * 100.0).round() / 100.0;
    Some(room.clamp(-MOST_CLEARANCE, MOST_CLEARANCE))
}

/// The strip and its key as they are cut, in millimeters with y up and the
/// strip's bottom-left corner at the origin.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Strip {
    /// The whole drawing's size: the strip with the key beside it.
    pub size: [f64; 2],
    pub outline: Vec<[f64; 2]>,
    /// The kerf row, tightest first.
    pub kerf_slots: Vec<Rect>,
    /// The kerf each slot of that row stands for.
    pub kerfs: Vec<f64>,
    /// The thickness row, tightest first.
    pub thickness_slots: Vec<Rect>,
    pub key: Vec<[f64; 2]>,
}

/// The strip for a material this thick.
pub fn strip(thickness: f64) -> Strip {
    let t = thickness;
    // The thickness row along the bottom, the kerf row above it.
    let low = MARGIN + MARK;
    let high = low + SLOT_LENGTH + GAP;
    let top = high + t + 1.0 + MARGIN + MARK;

    let mut x = MARGIN;
    let thickness_slots: Vec<Rect> = (0..THICKNESS_SLOTS)
        .map(|i| {
            let width = t - TIGHTEST + FIT_STEP * f64::from(i);
            let slot = Rect { min: [x, low], max: [x + width, low + SLOT_LENGTH] };
            x += width + GAP;
            slot
        })
        .collect();
    let thickness_row = x - GAP;

    let mut x = MARGIN;
    let kerf_slots: Vec<Rect> = (1..=KERF_SLOTS)
        .map(|slot| {
            let kerf = kerf_of(slot).expect("a slot of the row");
            let width = TAB - 2.0 * kerf;
            // Across the tab's thickness there is room to spare.
            let slot = Rect { min: [x, high], max: [x + width, high + t + 1.0] };
            x += width + GAP;
            slot
        })
        .collect();
    let length = thickness_row.max(x - GAP) + MARGIN;

    // Counter-clockwise from the bottom-left corner, with a notch under every
    // fifth thickness slot, one over the fifth kerf slot, and the corner cut
    // off above the tight end.
    let middle = |slot: &Rect| (slot.min[0] + slot.max[0]) / 2.0;
    let mut outline = vec![[0.0, 0.0]];
    for slot in thickness_slots.iter().skip(4).step_by(5) {
        let at = middle(slot);
        outline.extend([[at - MARK / 2.0, 0.0], [at - MARK / 2.0, MARK], [at + MARK / 2.0, MARK], [at + MARK / 2.0, 0.0]]);
    }
    outline.extend([[length, 0.0], [length, top]]);
    for slot in kerf_slots.iter().skip(4).step_by(5).rev() {
        let at = middle(slot);
        outline.extend([[at + MARK / 2.0, top], [at + MARK / 2.0, top - MARK], [at - MARK / 2.0, top - MARK], [at - MARK / 2.0, top]]);
    }
    outline.extend([[CORNER, top], [0.0, top - CORNER]]);

    // The key: a body to hold, with the tab standing up from its middle. The
    // tab is long enough to go right through the strip.
    let (body, hold, reach) = (3.0 * TAB, 16.0, t + 4.0);
    let left = length + GAP;
    let key = vec![
        [left, 0.0],
        [left + body, 0.0],
        [left + body, hold],
        [left + (body + TAB) / 2.0, hold],
        [left + (body + TAB) / 2.0, hold + reach],
        [left + (body - TAB) / 2.0, hold + reach],
        [left + (body - TAB) / 2.0, hold],
        [left, hold],
    ];
    let kerfs = (1..=KERF_SLOTS).filter_map(kerf_of).collect();
    Strip { size: [left + body, top.max(hold + reach)], outline, kerf_slots, kerfs, thickness_slots, key }
}

/// The strip as a sheet to export. Its paths are cut as drawn: the sheet's
/// kerf is none, so the file says to leave kerf offset off.
pub fn sheet(material: &Material) -> FlatSheet {
    let strip = strip(material.thickness);
    let hole = |r: &Rect| vec![r.min, [r.min[0], r.max[1]], r.max, [r.max[0], r.min[1]]];
    // Holes first, so they are cut before the strip comes loose.
    let mut cuts: Vec<Vec<[f64; 2]>> = strip.thickness_slots.iter().chain(&strip.kerf_slots).map(hole).collect();
    let strip_size = [strip.outline.iter().map(|p| p[0]).fold(0.0, f64::max), strip.outline.iter().map(|p| p[1]).fold(0.0, f64::max)];
    cuts.push(strip.outline);
    let key_size = [3.0 * TAB, strip.key.iter().map(|p| p[1]).fold(0.0, f64::max)];
    FlatSheet {
        material: format!("{} fit test", material.name),
        thickness: material.thickness,
        kerf: 0.0,
        width: strip.size[0],
        length: strip.size[1],
        stock: material.sheet,
        bed_limited: false,
        parts: vec![
            FlatPart { panel: PanelId(1), name: "Fit test strip".into(), size: strip_size, cuts, turned: false, oversized: false },
            FlatPart { panel: PanelId(2), name: "Fit test key".into(), size: key_size, cuts: vec![strip.key], turned: false, oversized: false },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_row_runs_from_tightest_to_loosest_in_steps_of_a_twentieth() {
        for t in [1.5, 3.0, 6.35, 12.0] {
            let strip = strip(t);
            assert_eq!((strip.kerf_slots.len(), strip.thickness_slots.len()), (9, 13));
            let widths = |row: &[Rect]| row.iter().map(Rect::width).collect::<Vec<_>>();
            for row in [widths(&strip.kerf_slots), widths(&strip.thickness_slots)] {
                assert!(row.windows(2).all(|w| (w[1] - w[0] - if row.len() == 9 { 0.1 } else { 0.05 }).abs() < 1e-9), "{row:?}");
            }
            // The kerf row ends at the tab's drawn width; the thickness row passes the typed thickness.
            assert!((strip.kerf_slots[8].width() - TAB).abs() < 1e-9);
            assert!((strip.thickness_slots[8].width() - t).abs() < 1e-9);
            // Along the tab's other dimension each row leaves play.
            assert!(strip.kerf_slots.iter().all(|s| s.length() > t + 0.9));
            assert!(strip.thickness_slots.iter().all(|s| s.length() > TAB + 1.9));
        }
    }

    #[test]
    fn a_pick_in_each_row_gives_the_kerf_and_the_snug_clearance() {
        // A laser that removes 0.2 mm: the 10 mm tab comes out 9.8 wide, and a
        // slot drawn 9.6 comes out 9.8. That is the fifth slot.
        let strip = strip(3.0);
        let kerf = 0.2;
        let first = strip.kerf_slots.iter().position(|s| s.width() + kerf >= TAB - kerf - 1e-9).unwrap() as u32 + 1;
        assert_eq!(first, 5);
        assert!((kerf_of(first).unwrap() - 0.2).abs() < 1e-12);
        assert_eq!((kerf_of(1), kerf_of(9), kerf_of(0), kerf_of(10)), (Some(0.4), Some(0.0), None, None));

        // Sheet typed as 3.0 that is really 2.95: the first thickness slot the
        // tab enters is the one that comes out at least 2.95 wide.
        let real = 2.95;
        let first = strip.thickness_slots.iter().position(|s| s.width() + kerf >= real - 1e-9).unwrap() as u32 + 1;
        let snug = snug_of(first, kerf).unwrap();
        // Slots cut with that clearance come out as wide as the real sheet.
        assert!((3.0 + snug - real).abs() < 1e-9, "{first} {snug}");
        assert_eq!((snug_of(0, kerf), snug_of(14, kerf)), (None, None));
        assert_eq!(snug_of(13, 0.0), Some(0.2));
    }

    #[test]
    fn the_strip_is_a_sound_drawing_with_every_slot_inside_it() {
        for t in [1.5, 3.0, 12.0] {
            let strip = strip(t);
            let sheet = sheet(&Material {
                id: crate::MaterialId(1),
                name: "Birch".into(),
                thickness: t,
                kerf: 0.15,
                sheet: crate::model::SheetSize { width: 600.0, length: 400.0 },
                grain: crate::model::Grain::None,
                joint_clearance: 0.0,
                press_clearance: -0.05,
                loose_clearance: 0.05,
            });
            assert_eq!(sheet.kerf, 0.0, "cut as drawn");
            assert_eq!(sheet.parts[0].cuts.len(), 9 + 13 + 1);
            assert!(crate::outline::signed_area(&strip.outline) > 0.0 && crate::outline::signed_area(&strip.key) > 0.0);
            let (length, top) = (sheet.parts[0].size[0], sheet.parts[0].size[1]);
            for slot in strip.kerf_slots.iter().chain(&strip.thickness_slots) {
                assert!(slot.min[0] >= 5.9 && slot.max[0] <= length - 5.9 && slot.min[1] >= 5.9 && slot.max[1] <= top - 5.9);
            }
            // No slot touches another.
            let all: Vec<&Rect> = strip.kerf_slots.iter().chain(&strip.thickness_slots).collect();
            for (i, a) in all.iter().enumerate() {
                for b in &all[i + 1..] {
                    assert!((0..2).any(|k| a.max[k] + 4.9 < b.min[k] || b.max[k] + 4.9 < a.min[k]));
                }
            }
            // The key sits clear of the strip.
            assert!(strip.key.iter().all(|p| p[0] >= length + 4.9));
            let svg = crate::export::svg(&sheet);
            assert!(svg.contains("Fit test key") && svg.contains("0 mm kerf"));
        }
    }
}
