//! The flat parts: every panel as it will be cut, adjusted for kerf and laid
//! out on sheets of its material.

use crate::id::PanelId;
use crate::joints::{Built, build};
use crate::model::Document;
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

/// One sheet of material with its parts in place. Positions are millimeters
/// from the sheet's bottom-left corner, with y up.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatSheet {
    pub material: String,
    pub thickness: f64,
    /// The kerf the cut paths have been adjusted for.
    pub kerf: f64,
    pub width: f64,
    pub length: f64,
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
    /// Whether the part is too big for the sheet it is shown on.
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

/// Lay out everything a design needs cut.
pub fn flat(document: &Document) -> Flat {
    flat_of(document, &build(document))
}

/// Lay out a design whose joints have already been worked out.
pub fn flat_of(document: &Document, built: &Built) -> Flat {
    let mut sheets = Vec::new();
    // Panels too narrow to joint are named together, once; any other joint
    // that could not be made as asked is named with its reason.
    let mut warnings: Vec<String> = Vec::new();
    if let Some((last, rest)) = built.too_narrow.split_last() {
        let names = if rest.is_empty() {
            last.clone()
        } else {
            format!("{} and {last}", rest.join(", "))
        };
        let verb = if rest.is_empty() { "is" } else { "are" };
        warnings.push(format!(
            "{names} {verb} too narrow to joint: {}",
            crate::joints::NARROW_RULE
        ));
    }
    warnings.extend(built.joints.iter().filter_map(|j| {
        let problem = j.problem.as_ref()?;
        let narrow = j.names.iter().any(|n| built.too_narrow.contains(n));
        (!narrow).then(|| {
            format!(
                "{} and {} are butt-jointed. {problem}",
                j.names[0], j.names[1]
            )
        })
    }));

    for material in &document.materials {
        let mut parts = Vec::new();
        for panel in document.panels.iter().filter(|p| p.material == material.id) {
            let drawn = match built.outline(panel.id) {
                Some(Ok(o)) => Region {
                    outer: o.outer.clone(),
                    holes: o.holes.clone(),
                },
                None => continue,
                Some(Err(problem)) => {
                    warnings.push(format!("{} is left out: {problem}", panel.name));
                    continue;
                }
            };
            let Ok(cut) = compensate_kerf(&drawn, material.kerf) else {
                warnings.push(format!(
                    "{} is left out: its outline could not be adjusted for kerf",
                    panel.name
                ));
                continue;
            };
            if cut.holes.len() < drawn.holes.len() {
                warnings.push(format!(
                    "{} has a hole narrower than the kerf, which will not be cut",
                    panel.name
                ));
            }
            let (drawn_lo, drawn_hi) = drawn.bounds();
            let (lo, hi) = cut.bounds();
            let moved = |points: &[[f64; 2]]| {
                points
                    .iter()
                    .map(|p| [p[0] - lo[0], p[1] - lo[1]])
                    .collect()
            };
            parts.push(Loose {
                panel: panel.id,
                name: panel.name.clone(),
                size: [drawn_hi[0] - drawn_lo[0], drawn_hi[1] - drawn_lo[1]],
                cut: Region {
                    outer: moved(&cut.outer),
                    holes: cut.holes.iter().map(|h| moved(h)).collect(),
                },
                extent: [hi[0] - lo[0], hi[1] - lo[1]],
            });
        }

        let (width, length) = (material.sheet.width, material.sheet.length);
        let sheet = |parts| FlatSheet {
            material: material.name.clone(),
            thickness: material.thickness,
            kerf: material.kerf,
            width,
            length,
            parts,
        };

        // Fill each sheet in rows, left to right and bottom to top, in the
        // order the panels were made. Proper nesting comes later.
        let mut too_big = Vec::new();
        let mut placed: Vec<FlatPart> = Vec::new();
        let (mut x, mut y, mut row_height) = (SPACING, SPACING, 0.0_f64);
        for part in parts {
            let [w, h] = part.extent;
            if w + 2.0 * SPACING > width || h + 2.0 * SPACING > length {
                // Too big for the sheet. It is never cut down to fit: it gets a
                // sheet to itself and a warning, and the choice stays the user's.
                warnings.push(format!(
                    "{} is larger than the {} × {} mm sheet of {}",
                    part.name, width, length, material.name
                ));
                too_big.push(sheet(vec![place(part, [SPACING, SPACING], true)]));
                continue;
            }
            if x + w + SPACING > width {
                x = SPACING;
                y += row_height + SPACING;
                row_height = 0.0;
            }
            if y + h + SPACING > length {
                sheets.push(sheet(std::mem::take(&mut placed)));
                (x, y, row_height) = (SPACING, SPACING, 0.0);
            }
            placed.push(place(part, [x, y], false));
            x += w + SPACING;
            row_height = row_height.max(h);
        }
        if !placed.is_empty() {
            sheets.push(sheet(placed));
        }
        // Parts that fit come first; the ones needing attention follow.
        sheets.append(&mut too_big);
    }
    Flat { sheets, warnings }
}

fn place(part: Loose, at: [f64; 2], oversized: bool) -> FlatPart {
    let moved = |points: &[[f64; 2]]| {
        points
            .iter()
            .map(|p| [p[0] + at[0], p[1] + at[1]])
            .collect::<Vec<_>>()
    };
    let mut cuts: Vec<Vec<[f64; 2]>> = part.cut.holes.iter().map(|h| moved(h)).collect();
    cuts.push(moved(&part.cut.outer));
    FlatPart {
        panel: part.panel,
        name: part.name,
        size: part.size,
        cuts,
        oversized,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::new_design;

    fn bounds(part: &FlatPart) -> ([f64; 2], [f64; 2]) {
        Region {
            outer: part.cuts.last().unwrap().clone(),
            holes: vec![],
        }
        .bounds()
    }

    #[test]
    fn a_panel_is_laid_out_one_kerf_larger_than_drawn() {
        for (w, d, kerf) in [
            (200.0, 120.0, 0.15),
            (10.0, 10.0, 0.05),
            (50.8, 25.4, 0.3),
            (590.0, 390.0, 0.2),
        ] {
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
            assert!(
                (hi[0] - lo[0] - (w + kerf)).abs() < 1e-9,
                "{w} × {d}, kerf {kerf}"
            );
            assert!(
                (hi[1] - lo[1] - (d + kerf)).abs() < 1e-9,
                "{w} × {d}, kerf {kerf}"
            );
            // Tucked into the sheet's corner, wherever it sits in the design.
            assert!((lo[0] - SPACING).abs() < 1e-9 && (lo[1] - SPACING).abs() < 1e-9);
            assert_eq!(flat.sheets[0].kerf, kerf);
        }
    }

    #[test]
    fn parts_fill_rows_then_sheets_without_touching() {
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
        for sheet in &flat.sheets {
            let boxes: Vec<_> = sheet.parts.iter().map(bounds).collect();
            for (i, (lo, hi)) in boxes.iter().enumerate() {
                assert!(lo[0] >= SPACING - 1e-9 && lo[1] >= SPACING - 1e-9);
                assert!(
                    hi[0] <= sheet.width - SPACING + 1e-9 && hi[1] <= sheet.length - SPACING + 1e-9
                );
                for (other_lo, other_hi) in &boxes[i + 1..] {
                    let apart_x = other_lo[0] - hi[0] >= SPACING - 1e-9
                        || lo[0] - other_hi[0] >= SPACING - 1e-9;
                    let apart_y = other_lo[1] - hi[1] >= SPACING - 1e-9
                        || lo[1] - other_hi[1] >= SPACING - 1e-9;
                    assert!(apart_x || apart_y, "two parts are closer than the spacing");
                }
            }
        }
        assert!(flat.warnings.is_empty());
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
        assert_eq!(
            flat.warnings,
            ["Panel 1 is larger than the 600 × 400 mm sheet of Birch ply"]
        );
        assert!(!flat.sheets[0].parts[0].oversized);
    }

    #[test]
    fn an_empty_design_has_nothing_to_cut() {
        let flat = flat(new_design().document());
        assert!(flat.sheets.is_empty() && flat.warnings.is_empty());
    }
}
