//! Files a laser can cut: SVG and LightBurn projects, one per sheet.
//!
//! Both are written in real millimeters, so there is no scale to get wrong.
//! The SVG states its size in mm with a matching viewBox, and LightBurn stores
//! millimeters natively.

use crate::flat::{Flat, FlatSheet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Cut lines are pure red, the usual convention for laser software. LightBurn's
/// third layer is the same red, so an imported SVG lands on the same layer.
pub const CUT_COLOR: &str = "#ff0000";
/// The LightBurn layer cut paths go on (its red layer).
const LIGHTBURN_CUT_LAYER: u32 = 2;

/// A kind of file that can be exported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Svg,
    /// A LightBurn project.
    Lbrn2,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Svg => "svg",
            Format::Lbrn2 => "lbrn2",
        }
    }

    /// The format a file name asks for, from its extension.
    pub fn of(path: &Path) -> Option<Format> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "svg" => Some(Format::Svg),
            "lbrn2" => Some(Format::Lbrn2),
            _ => None,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("there is nothing to export yet")]
    NothingToCut,
    /// A part is too big for its sheet, and is never cut down to fit unasked.
    #[error("{0}")]
    Oversized(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

/// Why a layout cannot be exported, if a part in it is too big for its sheet:
/// which parts, the area they must fit, and what the user can do about it.
pub fn oversized(flat: &Flat) -> Option<String> {
    let big = flat.oversized();
    let (first, sheet) = big.first()?;
    let who = match big.len() {
        1 => format!("{} is", first.name),
        2 => format!("{} and {} are", first.name, big[1].0.name),
        n => format!("{} and {} more parts are", first.name, n - 1),
    };
    let area = format!("{} × {} mm", number(sheet.width), number(sheet.length));
    let (limit, remedy) = if sheet.bed_limited {
        (format!("the {area} the laser's bed reaches"), "Make the part smaller, or set a larger laser bed")
    } else {
        (format!("the {area} sheet of {}", sheet.material), "Make the part smaller, or set a larger sheet size")
    };
    Some(format!("Nothing was exported: {who} larger than {limit}. {remedy} in the material card"))
}

/// The text of one sheet's file.
pub fn render(sheet: &FlatSheet, format: Format) -> String {
    match format {
        Format::Svg => svg(sheet),
        Format::Lbrn2 => lbrn2(sheet),
    }
}

/// Write every sheet of a design. One sheet goes to `path` itself; several go
/// to `name-1`, `name-2` and so on beside it. Returns the files written.
pub fn write(flat: &Flat, path: &Path, format: Format) -> Result<Vec<PathBuf>, ExportError> {
    if flat.sheets.is_empty() {
        return Err(ExportError::NothingToCut);
    }
    if let Some(problem) = oversized(flat) {
        return Err(ExportError::Oversized(problem));
    }
    let mut written = Vec::new();
    for (i, sheet) in flat.sheets.iter().enumerate() {
        let file = if flat.sheets.len() == 1 {
            path.with_extension(format.extension())
        } else {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            path.with_file_name(format!("{stem}-{}.{}", i + 1, format.extension()))
        };
        std::fs::write(&file, render(sheet, format))?;
        written.push(file);
    }
    Ok(written)
}

/// An SVG of one sheet. One user unit is one millimeter. SVG's y runs down the
/// page, so the sheet is flipped to keep it the way up it is shown in the app.
pub fn svg(sheet: &FlatSheet) -> String {
    let (w, h) = (number(sheet.width), number(sheet.length));
    let mut s = String::new();
    let _ = writeln!(s, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">"#
    );
    let _ = writeln!(s, "  <title>{}</title>", escape(&describe(sheet)));
    let _ = writeln!(s, r#"  <g id="cut" fill="none" stroke="{CUT_COLOR}" stroke-width="0.1">"#);
    for part in &sheet.parts {
        let _ = writeln!(s, r#"    <g id="panel-{}">"#, part.panel);
        let _ = writeln!(s, "      <title>{}</title>", escape(&part.name));
        for path in &part.cuts {
            let mut d = String::new();
            for (i, p) in path.iter().enumerate() {
                let _ = write!(d, "{}{} {} ", if i == 0 { "M" } else { "L" }, number(p[0]), number(sheet.length - p[1]));
            }
            let _ = writeln!(s, r#"      <path d="{d}Z"/>"#);
        }
        let _ = writeln!(s, "    </g>");
    }
    let _ = writeln!(s, "  </g>");
    s.push_str("</svg>\n");
    s
}

/// A LightBurn project of one sheet. Coordinates are millimeters from the
/// sheet's bottom-left corner with y up, which is how LightBurn reads a file
/// that mirrors neither axis.
///
/// The order of elements matters to LightBurn: it stops reading shapes if the
/// notes come before them, so the notes are written last.
pub fn lbrn2(sheet: &FlatSheet) -> String {
    let mut s = String::new();
    let _ = writeln!(s, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        s,
        r#"<LightBurnProject AppVersion="1.7.00" FormatVersion="1" MaterialHeight="0" MirrorX="False" MirrorY="False">"#
    );
    // Box CAD does not know the laser yet, so the layer carries cautious
    // placeholders and the notes say to set them.
    let _ = writeln!(s, r#"    <CutSetting type="Cut">"#);
    let _ = writeln!(s, r#"        <index Value="{LIGHTBURN_CUT_LAYER}"/>"#);
    let _ = writeln!(s, r#"        <name Value="Cut"/>"#);
    for power in ["minPower", "maxPower", "minPower2", "maxPower2"] {
        let _ = writeln!(s, r#"        <{power} Value="50"/>"#);
    }
    let _ = writeln!(s, r#"        <speed Value="10"/>"#);
    let _ = writeln!(s, r#"        <numPasses Value="1"/>"#);
    let _ = writeln!(s, r#"        <priority Value="0"/>"#);
    let _ = writeln!(s, r#"    </CutSetting>"#);
    for part in &sheet.parts {
        for path in &part.cuts {
            let mut vertices = String::new();
            for p in path {
                let _ = write!(vertices, "V{} {}c0x1c1x1", number(p[0]), number(p[1]));
            }
            let _ = writeln!(s, r#"    <Shape Type="Path" CutIndex="{LIGHTBURN_CUT_LAYER}">"#);
            let _ = writeln!(s, "        <XForm>1 0 0 1 0 0</XForm>");
            let _ = writeln!(s, "        <VertList>{vertices}</VertList>");
            let _ = writeln!(s, "        <PrimList>LineClosed</PrimList>");
            let _ = writeln!(s, "    </Shape>");
        }
    }
    let notes = format!("{} Set the Cut layer's speed and power for your laser before cutting.", describe(sheet));
    let _ = writeln!(s, r#"    <Notes ShowOnLoad="1" Notes="{}"/>"#, escape(&notes));
    s.push_str("</LightBurnProject>\n");
    s
}

/// One sentence saying what a sheet is and how it was prepared.
fn describe(sheet: &FlatSheet) -> String {
    let parts = match sheet.parts.len() {
        1 => "1 part".to_owned(),
        n => format!("{n} parts"),
    };
    format!(
        "Box CAD: {parts} in {} mm {}. Cut paths are already adjusted for a {} mm kerf: leave kerf offset off in your laser software, or it is applied twice.",
        number(sheet.thickness),
        sheet.material,
        number(sheet.kerf)
    )
}

/// A number with up to four decimals and no trailing zeros: a tenth of a micron.
fn number(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flat::flat;
    use crate::session::new_design;

    /// Every pair of numbers that follows `M` or `L` in an SVG's paths.
    fn svg_points(svg: &str) -> Vec<[f64; 2]> {
        let mut points = Vec::new();
        for d in svg.split(" d=\"").skip(1) {
            let d = &d[..d.find('"').unwrap()];
            for pair in d.split(['M', 'L', 'Z']).filter(|p| !p.trim().is_empty()) {
                let mut xy = pair.split_whitespace().map(|n| n.parse::<f64>().unwrap());
                points.push([xy.next().unwrap(), xy.next().unwrap()]);
            }
        }
        points
    }

    fn lbrn2_points(text: &str) -> Vec<[f64; 2]> {
        let mut points = Vec::new();
        for list in text.split("<VertList>").skip(1) {
            let list = &list[..list.find("</VertList>").unwrap()];
            for vertex in list.split('V').filter(|v| !v.is_empty()) {
                let xy = &vertex[..vertex.find('c').unwrap()];
                let mut xy = xy.split_whitespace().map(|n| n.parse::<f64>().unwrap());
                points.push([xy.next().unwrap(), xy.next().unwrap()]);
            }
        }
        points
    }

    fn extent(points: &[[f64; 2]]) -> [f64; 2] {
        [0, 1].map(|i| {
            let values = points.iter().map(|p| p[i]);
            values.clone().fold(f64::NEG_INFINITY, f64::max) - values.fold(f64::INFINITY, f64::min)
        })
    }

    #[test]
    fn both_files_hold_the_panel_at_its_cut_size_across_a_sweep() {
        for w in [10.0, 76.2, 200.0, 580.0] {
            for d in [10.0, 120.0, 380.0] {
                for (thickness, kerf) in [(1.5, 0.08), (3.0, 0.15), (6.0, 0.25)] {
                    let mut h = new_design();
                    let material = h.document().materials[0].id;
                    h.set_material_numbers(material, thickness, kerf).unwrap();
                    h.add_panel([0.0, 0.0], [w, d]).unwrap();
                    let flat = flat(h.document());
                    let sheet = &flat.sheets[0];
                    for (format, points) in [
                        (Format::Svg, svg_points(&svg(sheet))),
                        (Format::Lbrn2, lbrn2_points(&lbrn2(sheet))),
                    ] {
                        let [cw, cd] = extent(&points);
                        // Files carry four decimals, so allow a rounding step each side.
                        assert!((cw - (w + kerf)).abs() < 2.1e-4, "{format:?} {w} × {d}, kerf {kerf}: {cw}");
                        assert!((cd - (d + kerf)).abs() < 2.1e-4, "{format:?} {w} × {d}, kerf {kerf}: {cd}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_svg_is_in_real_millimeters_with_red_hairlines() {
        let mut h = new_design();
        h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        let flat = flat(h.document());
        let text = svg(&flat.sheets[0]);
        assert!(text.contains(r#"width="600mm" height="400mm" viewBox="0 0 600 400""#));
        assert!(text.contains(r##"fill="none" stroke="#ff0000" stroke-width="0.1""##));
        assert!(text.contains("<title>Panel 1</title>"));
        assert!(text.contains("already adjusted for a 0.15 mm kerf: leave kerf offset off"));
        assert_eq!(text.matches("<path").count(), 1);
        // The sheet's bottom-left is the SVG's bottom-left: the part sits near y = 400.
        let lowest = svg_points(&text).iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        assert!((lowest - (400.0 - crate::flat::SPACING)).abs() < 1e-3);
    }

    #[test]
    fn the_lightburn_project_is_laid_out_as_lightburn_expects() {
        let mut h = new_design();
        h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        let flat = flat(h.document());
        let text = lbrn2(&flat.sheets[0]);
        assert!(text.contains(r#"FormatVersion="1""#) && text.contains(r#"MirrorY="False""#));
        assert_eq!(text.matches("<CutSetting").count(), 1);
        assert_eq!(text.matches(r#"<Shape Type="Path" CutIndex="2">"#).count(), 1);
        assert!(text.contains("<PrimList>LineClosed</PrimList>"));
        // Notes come after every shape, or LightBurn stops reading shapes.
        assert!(text.find("<Notes").unwrap() > text.rfind("</Shape>").unwrap());
        assert!(text.contains("Set the Cut layer's speed and power"));
        assert!(text.contains("leave kerf offset off in your laser software"));
        // y is up from the sheet's bottom-left corner.
        let lowest = lbrn2_points(&text).iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        assert!((lowest - crate::flat::SPACING).abs() < 1e-3);
    }

    #[test]
    fn names_are_escaped_and_numbers_are_tidy() {
        assert_eq!(escape(r#"3 mm "clear" <acrylic> & co"#), "3 mm &quot;clear&quot; &lt;acrylic&gt; &amp; co");
        assert_eq!(number(3.0), "3");
        assert_eq!(number(0.15), "0.15");
        assert_eq!(number(200.075), "200.075");
        assert_eq!(number(1.0 / 3.0), "0.3333");
        assert_eq!(number(-0.00001), "0");
    }

    #[test]
    fn one_sheet_is_one_file_and_several_are_numbered() {
        let folder = std::env::temp_dir().join(format!("boxcad-export-tests-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();

        let mut h = new_design();
        assert!(matches!(write(&flat(h.document()), &folder.join("box.svg"), Format::Svg), Err(ExportError::NothingToCut)));

        h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        h.end_stroke();
        let files = write(&flat(h.document()), &folder.join("box"), Format::Lbrn2).unwrap();
        assert_eq!(files, [folder.join("box.lbrn2")]);
        assert!(std::fs::read_to_string(&files[0]).unwrap().starts_with("<?xml"));

        // A second panel that cannot share the first one's sheet.
        h.add_panel([0.0, 500.0], [500.0, 850.0]).unwrap();
        let files = write(&flat(h.document()), &folder.join("box.svg"), Format::Svg).unwrap();
        assert_eq!(files, [folder.join("box-1.svg"), folder.join("box-2.svg")]);
        assert_eq!(Format::of(&files[0]), Some(Format::Svg));
        assert_eq!(Format::of(Path::new("a.LBRN2")), Some(Format::Lbrn2));
        assert_eq!(Format::of(Path::new("a.dxf")), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
