//! Undo and redo: a document together with the edits that step it backward and
//! forward, and a note of which state was last saved.

use crate::edit::{Edit, EditError, Item, ItemId};
use crate::model::Document;
use std::path::{Path, PathBuf};

/// One entry in the undo or redo list.
#[derive(Debug, Clone)]
struct Step {
    /// What the user did, such as "Draw panel", for the history list.
    label: String,
    /// The edit that takes this step.
    edit: Edit,
    /// The state number the document has once the step is taken.
    leads_to: u64,
}

/// A document with its undo history. The history is kept in memory only; it is
/// not written to the project file.
#[derive(Debug, Clone)]
pub struct History {
    document: Document,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Every distinct state of the document gets its own number.
    state: u64,
    next_state: u64,
    saved_state: Option<u64>,
    /// Set while the newest undo step is a drag still in progress on this item.
    stroke: Option<ItemId>,
    /// The project file this design was opened from or last saved to.
    file: Option<PathBuf>,
}

impl History {
    /// Start a history at `document`, which counts as saved: use this for a new
    /// design or one just opened.
    pub fn new(document: Document) -> Self {
        History {
            document,
            undo: Vec::new(),
            redo: Vec::new(),
            state: 0,
            next_state: 1,
            saved_state: Some(0),
            stroke: None,
            file: None,
        }
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Issue an id for something about to be added. See [`Document::allocate_id`].
    pub fn allocate_id(&mut self) -> u64 {
        self.document.allocate_id()
    }

    /// Make an edit under a label for the history list. Anything that had been
    /// undone can no longer be redone.
    pub fn apply(&mut self, label: impl Into<String>, edit: Edit) -> Result<(), EditError> {
        let inverse = self.document.apply(edit)?;
        self.undo.push(Step {
            label: label.into(),
            edit: inverse,
            leads_to: self.state,
        });
        self.redo.clear();
        self.state = self.next_state;
        self.next_state += 1;
        self.stroke = None;
        Ok(())
    }

    /// Make an edit that begins a drag on `item`, such as adding the panel a
    /// drag is about to size. Later [`History::apply_stroke`] calls on the same
    /// item fold into this step.
    pub fn apply_opening_stroke(
        &mut self,
        label: impl Into<String>,
        edit: Edit,
        item: ItemId,
    ) -> Result<(), EditError> {
        self.apply(label, edit)?;
        self.stroke = Some(item);
        Ok(())
    }

    /// Replace an item as one moment of a drag. Every moment of a drag on the
    /// same item is one undo step: the first call makes the step and the rest
    /// fold into it, so undo returns to how things were before the drag began.
    pub fn apply_stroke(&mut self, label: impl Into<String>, item: Item) -> Result<(), EditError> {
        let id = item.id();
        if self.stroke != Some(id) {
            return self.apply_opening_stroke(label, Edit::Replace(item), id);
        }
        // The step already holds the edit that undoes the whole drag. This
        // moment's own inverse is not needed.
        self.document.apply(Edit::Replace(item))?;
        self.state = self.next_state;
        self.next_state += 1;
        Ok(())
    }

    /// Make any edit as one moment of a drag that changes several items at
    /// once. `key` names the drag: every moment under the same key is one undo
    /// step, as in [`History::apply_stroke`].
    pub fn apply_stroke_edit(
        &mut self,
        label: impl Into<String>,
        key: ItemId,
        edit: Edit,
    ) -> Result<(), EditError> {
        if self.stroke != Some(key) {
            return self.apply_opening_stroke(label, edit, key);
        }
        // Unlike a drag on one item, a later moment may change things an
        // earlier one left alone, so each moment's inverse is kept: undoing
        // the step undoes the newest moment first.
        let inverse = self.document.apply(edit)?;
        let step = self.undo.last_mut().expect("a drag in progress has a step");
        match &mut step.edit {
            Edit::Group(moments) => moments.insert(0, inverse),
            first => {
                *first = Edit::Group(vec![
                    inverse,
                    std::mem::replace(first, Edit::Group(Vec::new())),
                ])
            }
        }
        self.state = self.next_state;
        self.next_state += 1;
        Ok(())
    }

    /// Finish a drag. The next drag, even on the same item, is its own step.
    pub fn end_stroke(&mut self) {
        self.stroke = None;
    }

    /// Give up a drag in progress, putting everything back as it was before it
    /// began. Returns false if no drag was in progress.
    pub fn cancel_stroke(&mut self) -> bool {
        if self.stroke.is_none() {
            return false;
        }
        self.undo();
        self.redo.pop();
        true
    }

    /// Step back one edit. Returns its label, or `None` if there is nothing to undo.
    pub fn undo(&mut self) -> Option<String> {
        self.stroke = None;
        Self::step(
            &mut self.document,
            &mut self.state,
            &mut self.undo,
            &mut self.redo,
        )
    }

    /// Step forward one undone edit. Returns its label, or `None` if there is
    /// nothing to redo.
    pub fn redo(&mut self) -> Option<String> {
        self.stroke = None;
        Self::step(
            &mut self.document,
            &mut self.state,
            &mut self.redo,
            &mut self.undo,
        )
    }

    fn step(
        document: &mut Document,
        state: &mut u64,
        from: &mut Vec<Step>,
        to: &mut Vec<Step>,
    ) -> Option<String> {
        let step = from.pop()?;
        let back = document
            .apply(step.edit)
            .expect("a recorded edit applies to the state it was recorded for");
        to.push(Step {
            label: step.label.clone(),
            edit: back,
            leads_to: *state,
        });
        *state = step.leads_to;
        Some(step.label)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// What the next undo would undo, such as "Draw panel".
    pub fn next_undo(&self) -> Option<&str> {
        self.undo.last().map(|s| s.label.as_str())
    }

    /// What the next redo would redo.
    pub fn next_redo(&self) -> Option<&str> {
        self.redo.last().map(|s| s.label.as_str())
    }

    /// Labels of the edits that can be undone, oldest first.
    pub fn undo_labels(&self) -> impl Iterator<Item = &str> {
        self.undo.iter().map(|s| s.label.as_str())
    }

    /// Labels of the edits that can be redone, next one first.
    pub fn redo_labels(&self) -> impl Iterator<Item = &str> {
        self.redo.iter().rev().map(|s| s.label.as_str())
    }

    /// Record that the document as it is now has been written to its file.
    pub fn mark_saved(&mut self) {
        self.saved_state = Some(self.state);
    }

    /// The project file this design lives in, if it has ever been saved.
    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// Open a design from a project file. Its history starts empty.
    pub fn open(path: &Path) -> Result<Self, crate::file::FileError> {
        let mut history = History::new(crate::file::load(path)?);
        history.file = Some(path.to_owned());
        Ok(history)
    }

    /// Write the design to a project file, which becomes its file from now on.
    /// The undo history is kept, so a save can still be undone past.
    pub fn save_to(&mut self, path: &Path) -> Result<(), crate::file::FileError> {
        crate::file::save(path, &self.document)?;
        self.file = Some(path.to_owned());
        self.stroke = None;
        self.mark_saved();
        Ok(())
    }

    /// Whether the document differs from what was last saved. Undoing back to
    /// the saved state makes this false again.
    pub fn is_modified(&self) -> bool {
        self.saved_state != Some(self.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Item;
    use crate::id::ParameterId;
    use crate::model::Parameter;

    fn parameter(history: &mut History, name: &str, value: f64) -> Parameter {
        Parameter {
            id: ParameterId(history.allocate_id()),
            name: name.into(),
            value,
            unit: Default::default(),
        }
    }

    fn add(history: &mut History, name: &str) {
        let p = parameter(history, name, 1.0);
        history
            .apply(format!("Add {name}"), Edit::add(Item::Parameter(p)))
            .unwrap();
    }

    fn names(history: &History) -> Vec<&str> {
        history
            .document()
            .parameters
            .iter()
            .map(|p| p.name.as_str())
            .collect()
    }

    #[test]
    fn undo_and_redo_walk_the_list() {
        let mut h = History::new(Document::new("Test"));
        add(&mut h, "a");
        add(&mut h, "b");
        add(&mut h, "c");
        assert_eq!(
            h.undo_labels().collect::<Vec<_>>(),
            ["Add a", "Add b", "Add c"]
        );

        assert_eq!(h.next_undo(), Some("Add c"));
        assert_eq!(h.next_redo(), None);
        assert_eq!(h.undo().as_deref(), Some("Add c"));
        assert_eq!(h.next_redo(), Some("Add c"));
        assert_eq!(h.undo().as_deref(), Some("Add b"));
        assert_eq!(h.next_redo(), Some("Add b"));
        assert_eq!(names(&h), ["a"]);
        assert_eq!(h.redo_labels().collect::<Vec<_>>(), ["Add b", "Add c"]);

        assert_eq!(h.redo().as_deref(), Some("Add b"));
        assert_eq!(names(&h), ["a", "b"]);
        assert_eq!(h.redo().as_deref(), Some("Add c"));
        assert_eq!(names(&h), ["a", "b", "c"]);
        assert_eq!(h.redo(), None);

        while h.undo().is_some() {}
        assert!(names(&h).is_empty());
        assert_eq!(h.undo(), None);
    }

    #[test]
    fn a_new_edit_discards_what_was_undone() {
        let mut h = History::new(Document::new("Test"));
        add(&mut h, "a");
        add(&mut h, "b");
        h.undo();
        assert!(h.can_redo());
        add(&mut h, "c");
        assert!(!h.can_redo());
        assert_eq!(names(&h), ["a", "c"]);
    }

    #[test]
    fn a_refused_edit_is_not_recorded() {
        let mut h = History::new(Document::new("Test"));
        add(&mut h, "a");
        let clash = parameter(&mut h, "a", 2.0);
        assert!(
            h.apply("Add a again", Edit::add(Item::Parameter(clash)))
                .is_err()
        );
        assert_eq!(h.undo_labels().count(), 1);
    }

    #[test]
    fn a_drag_is_one_undo_step() {
        let mut h = History::new(Document::new("Test"));
        add(&mut h, "a");
        let original = h.document().parameters[0].clone();
        let at = |value: f64| {
            Item::Parameter(Parameter {
                value,
                ..original.clone()
            })
        };

        for value in [2.0, 3.0, 4.0] {
            h.apply_stroke("Drag a", at(value)).unwrap();
        }
        h.end_stroke();
        assert_eq!(h.document().parameters[0].value, 4.0);
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Add a", "Drag a"]);

        assert_eq!(h.undo().as_deref(), Some("Drag a"));
        assert_eq!(h.document().parameters[0].value, 1.0);
        h.redo();
        assert_eq!(h.document().parameters[0].value, 4.0);

        // A second drag on the same item, after the first ended, is a second step.
        h.apply_stroke("Drag a", at(9.0)).unwrap();
        assert_eq!(h.undo_labels().count(), 3);
    }

    #[test]
    fn a_drag_never_folds_into_an_unrelated_step() {
        let mut h = History::new(Document::new("Test"));
        add(&mut h, "a");
        add(&mut h, "b");
        let a = h.document().parameters[0].clone();
        let b = h.document().parameters[1].clone();

        h.apply_stroke(
            "Drag a",
            Item::Parameter(Parameter {
                value: 5.0,
                ..a.clone()
            }),
        )
        .unwrap();
        // Dragging something else, an ordinary edit, or an undo each end the drag.
        h.apply_stroke("Drag b", Item::Parameter(Parameter { value: 6.0, ..b }))
            .unwrap();
        h.apply_stroke(
            "Drag a",
            Item::Parameter(Parameter {
                value: 7.0,
                ..a.clone()
            }),
        )
        .unwrap();
        assert_eq!(
            h.undo_labels().collect::<Vec<_>>(),
            ["Add a", "Add b", "Drag a", "Drag b", "Drag a"]
        );
        add(&mut h, "c");
        h.apply_stroke(
            "Drag a",
            Item::Parameter(Parameter {
                value: 8.0,
                ..a.clone()
            }),
        )
        .unwrap();
        h.undo();
        h.apply_stroke("Drag a", Item::Parameter(Parameter { value: 9.0, ..a }))
            .unwrap();
        assert_eq!(h.undo_labels().count(), 7);
        h.undo();
        assert_eq!(h.document().parameters[0].value, 7.0);
    }

    #[test]
    fn a_cancelled_drag_leaves_no_trace() {
        let mut h = History::new(Document::new("Test"));
        add(&mut h, "a");
        h.mark_saved();
        let a = h.document().parameters[0].clone();
        assert!(!h.cancel_stroke(), "nothing to cancel yet");

        h.apply_stroke(
            "Drag a",
            Item::Parameter(Parameter {
                value: 5.0,
                ..a.clone()
            }),
        )
        .unwrap();
        h.apply_stroke(
            "Drag a",
            Item::Parameter(Parameter {
                value: 6.0,
                ..a.clone()
            }),
        )
        .unwrap();
        assert!(h.cancel_stroke());
        assert_eq!(h.document().parameters[0], a);
        assert!(!h.can_redo() && !h.is_modified());
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Add a"]);
        assert!(!h.cancel_stroke());

        // A drag that began by adding something takes that thing away again.
        let b = parameter(&mut h, "b", 1.0);
        let id = Item::Parameter(b.clone()).id();
        h.apply_opening_stroke("Draw b", Edit::add(Item::Parameter(b.clone())), id)
            .unwrap();
        h.apply_stroke("Draw b", Item::Parameter(Parameter { value: 2.0, ..b }))
            .unwrap();
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Add a", "Draw b"]);
        assert!(h.cancel_stroke());
        assert_eq!(names(&h), ["a"]);
    }

    #[test]
    fn a_refused_moment_of_a_drag_keeps_the_drag_going() {
        let mut h = History::new(Document::new("Test"));
        add(&mut h, "a");
        let a = h.document().parameters[0].clone();
        h.apply_stroke(
            "Drag a",
            Item::Parameter(Parameter {
                value: 5.0,
                ..a.clone()
            }),
        )
        .unwrap();
        assert!(
            h.apply_stroke(
                "Drag a",
                Item::Parameter(Parameter {
                    value: f64::NAN,
                    ..a.clone()
                })
            )
            .is_err()
        );
        h.apply_stroke("Drag a", Item::Parameter(Parameter { value: 6.0, ..a }))
            .unwrap();
        assert_eq!(h.undo_labels().count(), 2);
        assert_eq!(h.document().parameters[0].value, 6.0);
    }

    #[test]
    fn modified_tracks_the_saved_state() {
        let mut h = History::new(Document::new("Test"));
        assert!(!h.is_modified());
        add(&mut h, "a");
        assert!(h.is_modified());
        h.mark_saved();
        assert!(!h.is_modified());

        add(&mut h, "b");
        assert!(h.is_modified());
        h.undo();
        assert!(
            !h.is_modified(),
            "undoing back to the saved state is not a change"
        );
        h.undo();
        assert!(h.is_modified());
        h.redo();
        assert!(!h.is_modified());

        // Undo past the save, then edit: the saved state can no longer be reached.
        h.undo();
        add(&mut h, "c");
        h.undo();
        assert!(h.is_modified());
    }
}
