//! The flat parts: every panel as it will be cut, adjusted for kerf and
//! nested on sheets of its material.

use crate::id::PanelId;
use crate::joints::{Built, build};
use crate::model::{Document, SheetSize};
use crate::offset::{Region, compensate_kerf};
use serde::Serialize;

/// Space left around every part and at the sheet's edges, in millimeters.
pub const SPACING: f64 = 3.0;

/// Everything to cut for a design.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Flat {
    pub sheets: Vec<FlatSheet>,
    /// Things the user should know before cutting, one sentence each.
    pub warnings: Vec<String>,
}

impl Flat {
    /// The parts too big for their sheet, each with the area it has to fit:
    /// the reason export stops, if there are any.
    pub fn oversized(&self) -> Vec<(&FlatPart, &FlatSheet)> {
        self.sheets.iter().flat_map(|sheet| sheet.parts.iter().filter(|p| p.oversized).map(move |p| (p, sheet))).collect()
    }
}

/// One sheet of material with its parts in place. Positions are millimeters
/// from the sheet's bottom-left corner, with y up.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatSheet {
    pub material: String,
    pub thickness: f64,
    /// The kerf the cut paths have been adjusted for.
    pub kerf: f64,
    /// The area the parts are laid out on: the sheet, or as much of it as the
    /// laser's bed reaches.
    pub width: f64,
    pub length: f64,
    /// The size of the material's own sheets.
    pub stock: SheetSize,
    /// Whether the laser's bed, being smaller than the sheet, set the area.
    pub bed_limited: bool,
    pub parts: Vec<FlatPart>,
}

/// One part on a sheet.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatPart {
    pub panel: PanelId,
    pub name: String,
    /// What the part measures once cut, across its tabs and all.
    pub size: [f64; 2],
    /// The paths the laser follows, in sheet coordinates: holes first, so they
    /// are cut before the part comes loose, then the outside edge.
    pub cuts: Vec<Vec<[f64; 2]>>,
    /// Whether the part was turned a quarter turn to nest better.
    pub turned: bool,
    /// Whether the part is too big for the sheet it is shown on, either way round.
    pub oversized: bool,
}

/// A part ready to place: its cut paths with their lower-left corner at the origin.
struct Loose {
    panel: PanelId,
    name: String,
    size: [f64; 2],
    cut: Region,
    extent: [f64; 2],
}

/// Lay out everything a design needs cut, on a laser whose bed sets no limit.
pub fn flat(document: &Document) -> Flat {
    flat_of(document, &build(document), None)
}

/// Lay out a design whose joints have already been worked out, for a laser
/// with this bed. Parts are laid out on the smaller of the sheet and the bed.
pub fn flat_of(document: &Document, built: &Built, bed: Option<SheetSize>) -> Flat {
    let mut sheets = Vec::new();
    // Panels too narrow to joint are named together, once; any other joint
    // that could not be made as asked is named with its reason.
    let mut warnings: Vec<String> = Vec::new();
    if let Some((last, rest)) = built.too_narrow.split_last() {
        let names = if rest.is_empty() { last.clone() } else { format!("{} and {last}", rest.join(", ")) };
        let verb = if rest.is_empty() { "is" } else { "are" };
        warnings.push(format!("{names} {verb} too narrow to joint: {}", crate::joints::NARROW_RULE));
    }
    warnings.extend(built.joints.iter().filter_map(|j| {
        let problem = j.problem.as_ref()?;
        let narrow = j.names.iter().any(|n| built.too_narrow.contains(n));
        (!narrow).then(|| format!("{} and {} are butt-jointed. {problem}", j.names[0], j.names[1]))
    }));

    for material in &document.materials {
        let mut parts = Vec::new();
        for panel in document.panels.iter().filter(|p| p.material == material.id) {
            let drawn = match built.outline(panel.id) {
                Some(Ok(o)) => Region { outer: o.outer.clone(), holes: o.holes.clone() },
                None => continue,
                Some(Err(problem)) => {
                    warnings.push(format!("{} is left out: {problem}", panel.name));
                    continue;
                }
            };
            let Ok(cut) = compensate_kerf(&drawn, material.kerf) else {
                warnings.push(format!("{} is left out: its outline could not be adjusted for kerf", panel.name));
                continue;
            };
            if cut.holes.len() < drawn.holes.len() {
                warnings.push(format!("{} has a hole narrower than the kerf, which will not be cut", panel.name));
            }
            let (drawn_lo, drawn_hi) = drawn.bounds();
            let (lo, hi) = cut.bounds();
            let moved = |points: &[[f64; 2]]| points.iter().map(|p| [p[0] - lo[0], p[1] - lo[1]]).collect();
            parts.push(Loose {
                panel: panel.id,
                name: panel.name.clone(),
                size: [drawn_hi[0] - drawn_lo[0], drawn_hi[1] - drawn_lo[1]],
                cut: Region { outer: moved(&cut.outer), holes: cut.holes.iter().map(|h| moved(h)).collect() },
                extent: [hi[0] - lo[0], hi[1] - lo[1]],
            });
        }

        let (area, bed_limited) = crate::machine::reach(material.sheet, bed);
        let (width, length) = (area.width, area.length);
        let sheet = |parts| FlatSheet {
            material: material.name.clone(),
            thickness: material.thickness,
            kerf: material.kerf,
            width,
            length,
            stock: material.sheet,
            bed_limited,
            parts,
        };

        // Nest the parts by their bounding rectangles, each with the spacing
        // on its right and top; the sheet keeps the same spacing on its left
        // and bottom. A part may be turned a quarter turn to fit better.
        let room = [width - SPACING, length - SPACING];
        let sizes: Vec<[f64; 2]> = parts.iter().map(|p| [p.extent[0] + SPACING, p.extent[1] + SPACING]).collect();
        let mut where_to: Vec<Option<crate::nest::Placed>> = vec![None; parts.len()];
        for placed in crate::nest::pack(&sizes, room) {
            where_to[placed.index] = Some(placed);
        }
        let count = where_to.iter().flatten().map(|p| p.sheet + 1).max().unwrap_or(0);
        let mut nested: Vec<Vec<FlatPart>> = vec![Vec::new(); count];
        let mut too_big = Vec::new();
        // Each sheet lists its parts in the order the panels were made.
        for (part, placed) in parts.into_iter().zip(where_to) {
            match placed {
                Some(p) => nested[p.sheet].push(place(part, [p.at[0] + SPACING, p.at[1] + SPACING], p.turned, false)),
                None => {
                    // Too big for the sheet either way round. It is never cut
                    // down to fit: it gets a sheet to itself and a warning,
                    // and export stops until the user has made room for it.
                    warnings.push(if bed_limited {
                        format!(
                            "{} is larger than the {} × {} mm the laser's bed reaches on a sheet of {}",
                            part.name, width, length, material.name
                        )
                    } else {
                        format!("{} is larger than the {} × {} mm sheet of {}", part.name, width, length, material.name)
                    });
                    too_big.push(sheet(vec![place(part, [SPACING, SPACING], false, true)]));
                }
            }
        }
        sheets.extend(nested.into_iter().map(sheet));
        // Parts that fit come first; the ones needing attention follow.
        sheets.append(&mut too_big);
    }
    Flat { sheets, warnings }
}

/// Put a part on its sheet with its lower-left corner at `at`, turned a
/// quarter turn counter-clockwise first if asked.
fn place(part: Loose, at: [f64; 2], turned: bool, oversized: bool) -> FlatPart {
    let height = part.extent[1];
    let moved = |points: &[[f64; 2]]| {
        points
            .iter()
            // Turned, what was the part's top edge runs up its left side.
            .map(|p| if turned { [height - p[1], p[0]] } else { *p })
            .map(|p| [p[0] + at[0], p[1] + at[1]])
            .collect::<Vec<_>>()
    };
    let mut cuts: Vec<Vec<[f64; 2]>> = part.cut.holes.iter().map(|h| moved(h)).collect();
    cuts.push(moved(&part.cut.outer));
    FlatPart { panel: part.panel, name: part.name, size: part.size, cuts, turned, oversized }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::new_design;

    fn bounds(part: &FlatPart) -> ([f64; 2], [f64; 2]) {
        Region { outer: part.cuts.last().unwrap().clone(), holes: vec![] }.bounds()
    }

    #[test]
    fn a_panel_is_laid_out_one_kerf_larger_than_drawn() {
        for (w, d, kerf) in [(200.0, 120.0, 0.15), (10.0, 10.0, 0.05), (50.8, 25.4, 0.3), (590.0, 390.0, 0.2)] {
            let mut h = new_design();
            let material = h.document().materials[0].id;
            h.set_material_numbers(material, 3.0, kerf).unwrap();
            h.add_panel([40.0, -15.0], [40.0 + w, -15.0 + d]).unwrap();
            let flat = flat(h.document());
            assert!(flat.warnings.is_empty(), "{:?}", flat.warnings);
            assert_eq!(flat.sheets.len(), 1);
            let part = &flat.sheets[0].parts[0];
            assert!((part.size[0] - w).abs() < 1e-9 && (part.size[1] - d).abs() < 1e-9);
            let (lo, hi) = bounds(part);
            assert!((hi[0] - lo[0] - (w + kerf)).abs() < 1e-9, "{w} × {d}, kerf {kerf}");
            assert!((hi[1] - lo[1] - (d + kerf)).abs() < 1e-9, "{w} × {d}, kerf {kerf}");
            // Tucked into the sheet's corner, wherever it sits in the design.
            assert!((lo[0] - SPACING).abs() < 1e-9 && (lo[1] - SPACING).abs() < 1e-9);
            assert_eq!(flat.sheets[0].kerf, kerf);
        }
    }

    /// Every part is on its sheet, the spacing clear of the edges and of every other part.
    fn spaced(flat: &Flat) {
        for sheet in &flat.sheets {
            let boxes: Vec<_> = sheet.parts.iter().map(bounds).collect();
            for (i, (lo, hi)) in boxes.iter().enumerate() {
                assert!(lo[0] >= SPACING - 1e-9 && lo[1] >= SPACING - 1e-9);
                assert!(hi[0] <= sheet.width - SPACING + 1e-9 && hi[1] <= sheet.length - SPACING + 1e-9);
                for (other_lo, other_hi) in &boxes[i + 1..] {
                    let apart_x = other_lo[0] - hi[0] >= SPACING - 1e-9 || lo[0] - other_hi[0] >= SPACING - 1e-9;
                    let apart_y = other_lo[1] - hi[1] >= SPACING - 1e-9 || lo[1] - other_hi[1] >= SPACING - 1e-9;
                    assert!(apart_x || apart_y, "two parts are closer than the spacing");
                }
            }
        }
    }

    #[test]
    fn parts_are_nested_on_as_many_sheets_as_they_need_without_touching() {
        let mut h = new_design();
        for i in 0..11 {
            let x = i as f64 * 300.0;
            h.add_panel([x, 0.0], [x + 180.0, 150.0]).unwrap();
            h.end_stroke();
        }
        let flat = flat(h.document());
        // A 600 × 400 sheet holds three across and two up.
        let counts: Vec<usize> = flat.sheets.iter().map(|s| s.parts.len()).collect();
        assert_eq!(counts, [6, 5]);
        spaced(&flat);
        // Each sheet names its parts in the order they were drawn.
        let names: Vec<&str> = flat.sheets[1].parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Panel 7", "Panel 8", "Panel 9", "Panel 10", "Panel 11"]);
        assert!(flat.warnings.is_empty());
    }

    #[test]
    fn a_part_is_turned_a_quarter_turn_when_that_nests_better() {
        // Two 390 × 290 panels: as drawn only one fits a 600 × 400 sheet.
        // Turned, they stand side by side on one.
        let mut h = new_design();
        h.add_panel([0.0, 0.0], [390.0, 290.0]).unwrap();
        h.end_stroke();
        h.add_panel([500.0, 0.0], [890.0, 290.0]).unwrap();
        h.end_stroke();
        let flat = flat(h.document());
        assert_eq!(flat.sheets.len(), 1);
        spaced(&flat);
        for part in &flat.sheets[0].parts {
            assert!(part.turned);
            assert_eq!(part.size, [390.0, 290.0], "the size named is the part's own, however it lies");
            let (lo, hi) = bounds(part);
            assert!((hi[0] - lo[0] - 290.15).abs() < 1e-9 && (hi[1] - lo[1] - 390.15).abs() < 1e-9);
            // Still wound the same way: a turn is not a mirror image.
            assert!(crate::outline::signed_area(part.cuts.last().unwrap()) > 0.0);
        }

        // A jointed part keeps its shape when turned: same area, its tabs with it.
        let shape = crate::boxes::BoxShape { a: [0.0, 0.0], b: [390.0, 290.0], height: 80.0, floor: Default::default(), raised: 0.0 };
        let boxed = crate::sample::divided_box(shape, 3.0, 0.15, 0, 0).unwrap();
        let nested = super::flat(boxed.document());
        spaced(&nested);
        assert!(nested.oversized().is_empty());
        let floor = nested.sheets.iter().flat_map(|s| &s.parts).find(|p| p.name == "Floor").unwrap();
        let built = build(boxed.document());
        let id = boxed.document().panels[0].id;
        let drawn = built.outline(id).unwrap().as_ref().unwrap();
        let cut = compensate_kerf(&Region { outer: drawn.outer.clone(), holes: drawn.holes.clone() }, 0.15).unwrap();
        let area = |points: &[[f64; 2]]| crate::outline::signed_area(points);
        assert!((area(floor.cuts.last().unwrap()) - area(&cut.outer)).abs() < 1e-6);
    }

    /// How many sheets the old layout used: rows, left to right and bottom
    /// to top, in the order drawn, with nothing turned.
    fn sheets_in_rows(extents: &[[f64; 2]], width: f64, length: f64) -> usize {
        let (mut sheets, mut x, mut y, mut row) = (1, SPACING, SPACING, 0.0_f64);
        for [w, h] in extents {
            if x + w + SPACING > width {
                (x, y, row) = (SPACING, y + row + SPACING, 0.0);
            }
            if y + h + SPACING > length {
                sheets += 1;
                (x, y, row) = (SPACING, SPACING, 0.0);
            }
            x += w + SPACING;
            row = row.max(*h);
        }
        sheets
    }

    #[test]
    fn boxes_of_many_sizes_nest_soundly_and_never_on_more_sheets_than_rows_used() {
        let (mut designs, mut fewer, mut turned) = (0, 0, 0);
        for (w, l, height) in [(60.0, 44.0, 30.0), (120.0, 90.0, 50.0), (200.0, 120.0, 80.0), (300.0, 200.0, 100.0), (90.0, 250.0, 60.0), (350.0, 250.0, 120.0)] {
            for thickness in [1.5, 3.0, 6.0] {
                for (dividers, crossing) in [(0, 0), (2, 1), (3, 2)] {
                    for bed in [None, Some(SheetSize { width: 400.0, length: 300.0 }), Some(SheetSize { width: 380.0, length: 600.0 })] {
                        let shape = crate::boxes::BoxShape { a: [0.0, 0.0], b: [w, l], height, floor: Default::default(), raised: 0.0 };
                        let Ok(mut design) = crate::sample::divided_box(shape, thickness, 0.15, dividers, crossing) else { continue };
                        crate::sample::recut(&mut design, (thickness < 6.0).then_some(6.0), None).unwrap();
                        design.set_bed(bed);
                        let flat = design.flat();
                        spaced(&flat);
                        if !flat.oversized().is_empty() {
                            continue;
                        }
                        designs += 1;
                        let document = design.document();
                        let parts: usize = flat.sheets.iter().map(|s| s.parts.len()).sum();
                        assert_eq!(parts, document.panels.len(), "every panel is on a sheet once");
                        for material in &document.materials {
                            let on: Vec<&FlatSheet> = flat.sheets.iter().filter(|s| s.material == material.name).collect();
                            let Some(first) = on.first() else { continue };
                            // In the order drawn, as rows took them, each part as it was drawn.
                            let mut extents: Vec<(PanelId, [f64; 2])> = on
                                .iter()
                                .flat_map(|s| &s.parts)
                                .map(|p| {
                                    let (lo, hi) = bounds(p);
                                    let across = [hi[0] - lo[0], hi[1] - lo[1]];
                                    (p.panel, if p.turned { [across[1], across[0]] } else { across })
                                })
                                .collect();
                            extents.sort_by_key(|(panel, _)| *panel);
                            let extents: Vec<[f64; 2]> = extents.into_iter().map(|(_, e)| e).collect();
                            // Rows could not place what only fits turned; such a design has no row count to beat.
                            if extents.iter().any(|e| e[0] + 2.0 * SPACING > first.width || e[1] + 2.0 * SPACING > first.length) {
                                continue;
                            }
                            let rows = sheets_in_rows(&extents, first.width, first.length);
                            assert!(on.len() <= rows, "{w} × {l} × {height} in {thickness}: {} sheets, rows used {rows}", on.len());
                            fewer += usize::from(on.len() < rows);
                        }
                        turned += usize::from(flat.sheets.iter().flat_map(|s| &s.parts).any(|p| p.turned));
                    }
                }
            }
        }
        assert!(designs > 100, "{designs}");
        assert!(fewer > 0 && turned > 0, "nesting saved a sheet {fewer} times and turned parts in {turned} designs");
        println!("{designs} designs; fewer sheets than rows for {fewer} materials; parts turned in {turned} designs");
    }

    #[test]
    fn a_part_too_big_for_the_sheet_is_kept_whole_and_flagged() {
        let mut h = new_design();
        h.add_panel([0.0, 0.0], [700.0, 100.0]).unwrap();
        h.end_stroke();
        h.add_panel([0.0, 200.0], [50.0, 250.0]).unwrap();
        let flat = flat(h.document());
        assert_eq!(flat.sheets.len(), 2);
        let big = &flat.sheets[1].parts[0];
        assert!(big.oversized);
        let (lo, hi) = bounds(big);
        assert!((hi[0] - lo[0] - 700.15).abs() < 1e-9, "it is not cut down");
        assert_eq!(flat.warnings, ["Panel 1 is larger than the 600 × 400 mm sheet of Birch ply"]);
        assert!(!flat.sheets[0].parts[0].oversized);
        let oversized = flat.oversized();
        assert_eq!(oversized.len(), 1);
        assert_eq!((oversized[0].0.name.as_str(), oversized[0].1.width), ("Panel 1", 600.0));

        // Too long as drawn but not when turned is not too big at all.
        let mut h = new_design();
        h.add_panel([0.0, 0.0], [100.0, 550.0]).unwrap();
        let flat = super::flat(h.document());
        assert!(flat.oversized().is_empty() && flat.warnings.is_empty());
        assert!(flat.sheets[0].parts[0].turned);
    }

    #[test]
    fn an_empty_design_has_nothing_to_cut() {
        let flat = flat(new_design().document());
        assert!(flat.sheets.is_empty() && flat.warnings.is_empty());
    }
}
