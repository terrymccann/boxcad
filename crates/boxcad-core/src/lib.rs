//! Box CAD's core: the document model and all cut geometry.
//!
//! This crate has no UI dependency. The app and the command-line tool both call
//! it, and the interface never computes geometry of its own.
//!
//! Conventions, everywhere in the core:
//! - Lengths are millimeters. Inches exist only as a display setting.
//! - Angles are degrees, counter-clockwise.
//! - Space is right-handed with Z up. The ground is the XY plane.

pub mod attach;
pub mod boxes;
pub mod edit;
pub mod export;
pub mod file;
pub mod fit_test;
pub mod flat;
pub mod history;
pub mod id;
pub mod joints;
pub mod library;
pub mod machine;
pub mod license;
pub mod model;
pub mod nest;
pub mod offset;
pub mod outline;
pub mod rect;
pub mod sample;
pub mod scene;
pub mod session;
pub mod snap;

pub use edit::{Edit, EditError, Item, ItemId};
pub use history::History;
pub use scene::{EdgeView, PanelView, Scene, scene};
pub use session::{App, AppSnapshot, Request, Snapshot};
pub use id::{AttachmentId, EntityId, JointId, MaterialId, PanelId, ParameterId, SketchId};
pub use model::{
    Along, Attachment, DisplayUnits, Document, Entity, Fit, Grain, Joint, JointEnd, JointKind, Material, ModelError, Panel, Parameter,
    ParameterUnit, Span,
    Plane, Shape, SheetSize, Sketch, ThicknessSide,
};

/// The core library's version, which follows the app's.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_three_numbers_with_an_optional_pre_release_label() {
        // Such as 0.2.0, or 0.2.0-beta.1 for a pre-release.
        let (numbers, label) = match version().split_once('-') {
            Some((numbers, label)) => (numbers, Some(label)),
            None => (version(), None),
        };
        let parts: Vec<&str> = numbers.split('.').collect();
        assert_eq!(parts.len(), 3, "expected major.minor.patch, got {}", version());
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()));
        assert!(label.is_none_or(|l| !l.is_empty()));
    }
}
