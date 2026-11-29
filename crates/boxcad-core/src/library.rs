//! The materials library: the sheet stocks a user keeps on hand, saved on
//! their machine and shared by every design. A design holds its own copy of
//! each material it uses, so re-measuring a library entry never changes what
//! an old project cuts.

use crate::model::{Grain, Material, SheetSize};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One sheet stock in the library: a design's material without its place in a design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub name: String,
    pub thickness: f64,
    pub kerf: f64,
    pub sheet: SheetSize,
    #[serde(default)]
    pub grain: Grain,
    #[serde(default)]
    pub joint_clearance: f64,
    pub press_clearance: f64,
    pub loose_clearance: f64,
}

impl LibraryEntry {
    pub fn of(material: &Material) -> Self {
        LibraryEntry {
            name: material.name.clone(),
            thickness: material.thickness,
            kerf: material.kerf,
            sheet: material.sheet,
            grain: material.grain,
            joint_clearance: material.joint_clearance,
            press_clearance: material.press_clearance,
            loose_clearance: material.loose_clearance,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    materials: Vec<LibraryEntry>,
}

/// Version 2 adds each entry's press and loose clearances.
const VERSION: u32 = 2;

/// The library, kept in a small file in the app's data folder.
#[derive(Debug, Clone)]
pub struct MaterialLibrary {
    /// `None` keeps everything in memory, for tests and when no folder can be found.
    file: Option<PathBuf>,
    entries: Vec<LibraryEntry>,
    /// The file was there but could not be read, so it is set aside before
    /// anything is written over it.
    damaged: bool,
}

impl MaterialLibrary {
    /// Open the library in `folder`. With no file there yet it starts empty.
    pub fn open(folder: Option<&Path>) -> Self {
        let file = folder.map(|f| f.join("materials.json"));
        let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok());
        let saved = text.as_deref().map(|text| {
            let mut file: serde_json::Value = serde_json::from_str(text)?;
            crate::file::add_fits(file.get_mut("materials"));
            serde_json::from_value::<Saved>(file)
        });
        let (entries, damaged) = match saved {
            Some(Ok(saved)) if saved.version <= VERSION => (saved.materials, false),
            // Unreadable, or written by a newer version of the app.
            Some(_) => (Vec::new(), true),
            None => (Vec::new(), false),
        };
        MaterialLibrary { file, entries, damaged }
    }

    /// A library that is never saved.
    pub fn in_memory() -> Self {
        MaterialLibrary::open(None)
    }

    /// Every entry, in order of name.
    pub fn entries(&self) -> &[LibraryEntry] {
        &self.entries
    }

    pub fn entry(&self, name: &str) -> Option<&LibraryEntry> {
        self.entries.iter().find(|e| e.name == name)
    }

    /// Keep a material in the library, in place of any entry of the same name.
    pub fn keep(&mut self, entry: LibraryEntry) -> Result<(), String> {
        self.entries.retain(|e| e.name != entry.name);
        self.entries.push(entry);
        self.entries.sort_by_key(|e| e.name.to_lowercase());
        self.save()
    }

    /// Take an entry out of the library. Designs that copied it keep their copy.
    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        if self.entry(name).is_none() {
            return Err(format!("The library has no material called {name}"));
        }
        self.entries.retain(|e| e.name != name);
        self.save()
    }

    fn save(&mut self) -> Result<(), String> {
        let Some(file) = &self.file else { return Ok(()) };
        let failed = |e: std::io::Error| format!("The materials library could not be saved: {e}");
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        if self.damaged {
            std::fs::rename(file, file.with_file_name("materials-unreadable.json")).map_err(failed)?;
            self.damaged = false;
        }
        let saved = Saved { version: VERSION, materials: self.entries.clone() };
        let text = serde_json::to_string_pretty(&saved).expect("a library is plain data");
        std::fs::write(file, text).map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, thickness: f64) -> LibraryEntry {
        LibraryEntry {
            name: name.into(),
            thickness,
            kerf: 0.15,
            sheet: SheetSize { width: 600.0, length: 400.0 },
            grain: Grain::None,
            joint_clearance: 0.05,
            press_clearance: 0.0,
            loose_clearance: 0.1,
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("boxcad-library-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn what_is_kept_is_there_the_next_time_the_app_starts() {
        let folder = scratch("kept");
        let mut library = MaterialLibrary::open(Some(&folder));
        assert!(library.entries().is_empty());
        library.keep(entry("MDF 6 mm", 5.8)).unwrap();
        library.keep(entry("birch 3 mm", 2.8)).unwrap();
        // Keeping the same name again replaces the entry.
        library.keep(entry("MDF 6 mm", 5.9)).unwrap();

        let again = MaterialLibrary::open(Some(&folder));
        let names: Vec<&str> = again.entries().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["birch 3 mm", "MDF 6 mm"], "in order of name, whatever the case");
        assert_eq!(again.entry("MDF 6 mm").unwrap().thickness, 5.9);
        assert_eq!(again.entry("MDF 6 mm").unwrap().joint_clearance, 0.05);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn removing_an_entry_is_saved_and_a_missing_one_is_refused() {
        let folder = scratch("removed");
        let mut library = MaterialLibrary::open(Some(&folder));
        library.keep(entry("Acrylic", 3.0)).unwrap();
        library.remove("Acrylic").unwrap();
        assert_eq!(library.remove("Acrylic").unwrap_err(), "The library has no material called Acrylic");
        assert!(MaterialLibrary::open(Some(&folder)).entries().is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_read_is_set_aside_not_written_over() {
        let folder = scratch("damaged");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("materials.json"), "not a library").unwrap();
        let mut library = MaterialLibrary::open(Some(&folder));
        assert!(library.entries().is_empty());
        library.keep(entry("Acrylic", 3.0)).unwrap();
        assert_eq!(std::fs::read_to_string(folder.join("materials-unreadable.json")).unwrap(), "not a library");
        assert_eq!(MaterialLibrary::open(Some(&folder)).entries().len(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_library_saved_before_press_and_loose_fits_still_opens() {
        let folder = scratch("older");
        std::fs::create_dir_all(&folder).unwrap();
        let old = r#"{ "version": 1, "materials": [{ "name": "Birch", "thickness": 2.8, "kerf": 0.12,
            "sheet": { "width": 600.0, "length": 400.0 }, "grain": "none", "joint_clearance": 0.1 }] }"#;
        std::fs::write(folder.join("materials.json"), old).unwrap();
        let library = MaterialLibrary::open(Some(&folder));
        let birch = library.entry("Birch").unwrap();
        assert_eq!((birch.press_clearance, birch.joint_clearance), (0.05, 0.1));
        assert!((birch.loose_clearance - 0.15).abs() < 1e-12);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn with_no_folder_it_works_in_memory() {
        let mut library = MaterialLibrary::in_memory();
        library.keep(entry("Acrylic", 3.0)).unwrap();
        assert_eq!(library.entries().len(), 1);
    }
}
