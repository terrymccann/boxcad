//! The machine: what is true of the laser on this desk, whatever is being
//! designed. It is saved on the user's machine, not in a project, so a project
//! opened on another laser is laid out for that one.

use crate::model::SheetSize;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The longest a bed side may be, in millimeters: well past any laser sold.
pub const LONGEST_BED: f64 = 10_000.0;

#[derive(Serialize, Deserialize, Default)]
struct Saved {
    version: u32,
    /// The area the laser can cut, if the user has said.
    #[serde(default)]
    bed: Option<SheetSize>,
}

const VERSION: u32 = 1;

/// The machine's settings, kept in a small file in the app's data folder.
#[derive(Debug, Clone)]
pub struct Machine {
    /// `None` keeps everything in memory, for tests and when no folder can be found.
    file: Option<PathBuf>,
    bed: Option<SheetSize>,
}

impl Machine {
    /// Open the settings in `folder`. With no file there, or one that cannot
    /// be read, no bed size is set.
    pub fn open(folder: Option<&Path>) -> Self {
        let file = folder.map(|f| f.join("machine.json"));
        let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
        let saved = text.and_then(|text| serde_json::from_str::<Saved>(&text).ok()).unwrap_or_default();
        let bed = saved.bed.filter(|bed| sound(bed.width) && sound(bed.length));
        Machine { file, bed }
    }

    /// Settings that are never saved.
    pub fn in_memory() -> Self {
        Machine::open(None)
    }

    /// The area the laser can cut, if the user has said.
    pub fn bed(&self) -> Option<SheetSize> {
        self.bed
    }

    /// Say how big the laser's bed is, or with `None` that it sets no limit.
    pub fn set_bed(&mut self, bed: Option<SheetSize>) -> Result<(), String> {
        if let Some(bed) = bed {
            for (side, name) in [(bed.width, "Bed width"), (bed.length, "Bed length")] {
                if !sound(side) {
                    return Err(format!("{name} must be more than 0 and at most {LONGEST_BED} mm"));
                }
            }
        }
        self.bed = bed;
        let Some(file) = &self.file else { return Ok(()) };
        let failed = |e: std::io::Error| format!("The laser's settings could not be saved: {e}");
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        let text = serde_json::to_string_pretty(&Saved { version: VERSION, bed }).expect("settings are plain data");
        std::fs::write(file, text).map_err(failed)
    }
}

fn sound(side: f64) -> bool {
    side.is_finite() && side > 0.0 && side <= LONGEST_BED
}

/// The area parts are laid out on: the most that fits both the sheet and the
/// laser's bed, with the sheet lying on the bed whichever way leaves more of
/// it in reach. The second value says whether the bed took anything away.
pub fn reach(sheet: SheetSize, bed: Option<SheetSize>) -> (SheetSize, bool) {
    let Some(bed) = bed else { return (sheet, false) };
    let within = |bed_width: f64, bed_length: f64| SheetSize { width: sheet.width.min(bed_width), length: sheet.length.min(bed_length) };
    let (along, across) = (within(bed.width, bed.length), within(bed.length, bed.width));
    // As typed unless turning the sheet a quarter turn on the bed reaches more of it.
    let area = if across.width * across.length > along.width * along.length { across } else { along };
    (area, area != sheet)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(width: f64, length: f64) -> SheetSize {
        SheetSize { width, length }
    }

    #[test]
    fn the_bed_size_is_there_the_next_time_the_app_starts() {
        let folder = std::env::temp_dir().join(format!("boxcad-machine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut machine = Machine::open(Some(&folder));
        assert_eq!(machine.bed(), None);
        machine.set_bed(Some(size(400.0, 300.0))).unwrap();
        assert_eq!(Machine::open(Some(&folder)).bed(), Some(size(400.0, 300.0)));
        machine.set_bed(None).unwrap();
        assert_eq!(Machine::open(Some(&folder)).bed(), None);
        // A file that cannot be read means no limit, not a broken app.
        std::fs::write(folder.join("machine.json"), "{ not json").unwrap();
        assert_eq!(Machine::open(Some(&folder)).bed(), None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_bed_must_have_a_real_size() {
        let mut machine = Machine::in_memory();
        assert_eq!(machine.set_bed(Some(size(0.0, 300.0))).unwrap_err(), "Bed width must be more than 0 and at most 10000 mm");
        assert_eq!(machine.set_bed(Some(size(400.0, f64::NAN))).unwrap_err(), "Bed length must be more than 0 and at most 10000 mm");
        assert_eq!(machine.bed(), None, "a refused size changes nothing");
    }

    #[test]
    fn parts_are_laid_out_on_what_both_the_sheet_and_the_bed_allow() {
        let sheet = size(600.0, 400.0);
        assert_eq!(reach(sheet, None), (sheet, false));
        // A bed bigger than the sheet takes nothing away, either way round.
        assert_eq!(reach(sheet, Some(size(900.0, 600.0))), (sheet, false));
        assert_eq!(reach(sheet, Some(size(400.0, 600.0))), (sheet, false));
        // A smaller bed limits both sides.
        assert_eq!(reach(sheet, Some(size(400.0, 300.0))), (size(400.0, 300.0), true));
        // A bed longer but narrower than the sheet limits one side only.
        assert_eq!(reach(sheet, Some(size(1000.0, 250.0))), (size(600.0, 250.0), true));
        // Typed the other way round, the same bed reaches the same area: the
        // sheet goes on the bed whichever way leaves more of it in reach.
        assert_eq!(reach(sheet, Some(size(250.0, 1000.0))), (size(600.0, 250.0), true));
        // When neither way reaches more, the bed is taken as typed.
        assert_eq!(reach(sheet, Some(size(300.0, 400.0))), (size(300.0, 400.0), true));
    }
}
