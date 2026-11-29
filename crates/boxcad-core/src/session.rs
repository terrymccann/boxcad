//! What the app asks of an open design: a snapshot of everything the interface
//! shows, and the changes its controls make. Each change is one labelled edit,
//! so it can be undone. The shell passes these straight through.

use crate::boxes::{BoxError, BoxShape, FloorFit};
use crate::edit::{Edit, EditError, Item, ItemId};
use crate::export::Format;
use crate::flat::{Flat, flat, flat_of};
use crate::history::History;
use crate::id::{EntityId, JointId, MaterialId, PanelId, SketchId};
use crate::license::{Date, LicenseStore, Standing};
use crate::model::{
    DisplayUnits, Document, Grain, Joint, JointEnd, JointKind, Material, Panel, Plane, SheetSize, Sketch,
    ThicknessSide,
};
use crate::rect::{Rect, Side, rect_of, reshaped, side_of};
use crate::scene::{Scene, scene_of};
use crate::snap::{Snap, snap_move};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The smallest a panel can be dragged in either direction, in millimeters.
pub const SMALLEST_DRAGGED: f64 = 1.0;

/// Why the app could not do what was asked. The message is shown to the user.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SessionError {
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error("Could not {doing} \"{file}\": {problem}")]
    File { doing: &'static str, file: String, problem: String },
    #[error("That request is not about a design")]
    NotADesignRequest,
    #[error("Draw a panel before exporting")]
    NothingToExport,
    #[error("Add a material before drawing a panel")]
    NoMaterial,
    #[error("That panel no longer exists")]
    NoSuchPanel,
    #[error("That edge no longer exists")]
    NoSuchEdge,
    #[error("Panel {0} must be greater than zero")]
    TooSmall(&'static str),
    #[error("Only rectangular panels can be resized this way for now")]
    NotRectangular,
    #[error("A panel must lie on a flat plane with square axes")]
    BadPlane,
    #[error(transparent)]
    Box(#[from] BoxError),
    #[error("That box no longer exists")]
    NoSuchBox,
    #[error("Those two panels do not meet")]
    NoSuchJoint,
    #[error("Move distance must be a number")]
    BadMove,
}

/// Something the interface asks of the open design. This is the whole of what
/// the app can do to a design, in one place, so the shell that carries requests
/// from the interface has nothing to decide.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "command", content = "args", rename_all = "snake_case")]
pub enum Request {
    /// Change nothing; just report how the design looks.
    Snapshot,
    /// Put the open design away and start an empty one.
    New,
    /// Put the open design away and open a project file.
    Open { path: PathBuf },
    /// Write the design to a project file, which becomes its file.
    Save { path: PathBuf },
    /// Write the flat parts as files a laser can cut, one per sheet.
    Export { path: PathBuf, format: Format },
    Undo,
    Redo,
    /// Thickness and kerf in millimeters.
    SetMaterialNumbers { id: MaterialId, thickness: f64, kerf: f64 },
    /// The extra room cut into a material's slots and notches, in millimeters.
    SetMaterialClearance { id: MaterialId, clearance: f64 },
    /// Choose how two panels that meet are joined. Without a finger width or
    /// count, the app chooses them.
    SetJoint {
        a: PanelId,
        b: PanelId,
        kind: JointKind,
        #[serde(default)]
        finger_width: Option<f64>,
        #[serde(default)]
        finger_count: Option<u32>,
    },
    /// Make the same choice for several joints at once, each named by its two panels.
    SetJoints {
        joints: Vec<[PanelId; 2]>,
        kind: JointKind,
        #[serde(default)]
        finger_width: Option<f64>,
        #[serde(default)]
        finger_count: Option<u32>,
    },
    /// The size of the sheets a material comes in, in millimeters.
    SetMaterialSheet { id: MaterialId, width: f64, length: f64 },
    SetDisplayUnits { units: DisplayUnits },
    /// Start drawing a rectangular panel between two corners, given in the
    /// x and y of the plane it is drawn on. Without a plane it lies on the ground.
    AddPanel {
        a: [f64; 2],
        b: [f64; 2],
        #[serde(default = "Plane::ground")]
        plane: Plane,
    },
    /// Start drawing an open box: a floor and four walls. `a` and `b` are
    /// opposite corners of its outside on the ground, and `height` is the
    /// box height.
    AddBox {
        a: [f64; 2],
        b: [f64; 2],
        height: f64,
        #[serde(default)]
        floor: FloorFit,
        #[serde(default)]
        raised: f64,
    },
    /// Reshape a box while it is being drawn. `panels` are its floor and its
    /// front, back, left and right walls, in that order.
    SetBox {
        panels: [PanelId; 5],
        a: [f64; 2],
        b: [f64; 2],
        height: f64,
        #[serde(default)]
        floor: FloorFit,
        #[serde(default)]
        raised: f64,
        in_drag: bool,
    },
    SetPanelRect { id: PanelId, a: [f64; 2], b: [f64; 2], in_drag: bool },
    SetPanelSize { id: PanelId, width: f64, length: f64 },
    MovePanelEdge { id: PanelId, edge: EntityId, to: [f64; 2], in_drag: bool },
    DeletePanel { id: PanelId },
    /// Move a panel by a distance along the world's X, Y and Z. With `snap`,
    /// a reach in millimeters, a sideways move is nudged to line the panel up
    /// with whatever is within that reach.
    MovePanel {
        id: PanelId,
        by: [f64; 3],
        #[serde(default)]
        snap: Option<f64>,
        in_drag: bool,
    },
    /// Make a copy of a panel in the same place, ready to be moved. This
    /// begins a drag: moving the copy with `in_drag` set is the same undo step.
    CopyPanel { id: PanelId },
    /// Enter a license key.
    EnterLicense { key: String },
    /// Forget the license key, for moving it to another computer.
    RemoveLicense,
    /// A drag has finished: the next one is its own undo step.
    EndStroke,
    /// A drag was abandoned: put everything back as it was before it began.
    CancelStroke,
}

/// The running app: the open design, and the license or trial it runs under.
/// The shell holds one of these and passes every request to it.
pub struct App {
    design: History,
    license: LicenseStore,
    today: fn() -> Date,
    released: Date,
}

/// Everything the interface shows: the open design, and where the app stands
/// on its license.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppSnapshot {
    #[serde(flatten)]
    pub design: Snapshot,
    pub license: Standing,
}

impl App {
    /// Start the app as a user runs it: an empty design, and the license
    /// record from the app's data folder.
    pub fn start() -> Self {
        let folder = crate::license::data_folder();
        let license = LicenseStore::open(folder.as_deref(), crate::license::PUBLIC_KEYS, Date::today());
        App::with(license, Date::today, crate::license::release_date())
    }

    /// Start with a given license record, clock and release date.
    pub fn with(license: LicenseStore, today: fn() -> Date, released: Date) -> Self {
        App { design: new_design(), license, today, released }
    }

    pub fn snapshot(&self) -> AppSnapshot {
        AppSnapshot { design: self.design.snapshot(), license: self.standing() }
    }

    fn standing(&self) -> Standing {
        self.license.standing((self.today)(), self.released)
    }

    /// Do what the interface asked and report how things now stand, or say in
    /// a sentence why it was refused.
    pub fn request(&mut self, request: Request) -> Result<AppSnapshot, String> {
        match request {
            Request::EnterLicense { key } => {
                self.license.enter(&key).map_err(|problem| problem.to_string())?;
            }
            Request::RemoveLicense => self.license.remove(),
            Request::Export { .. } if !self.standing().may_export() => {
                return Err("The trial has ended. Enter a license to export".to_owned());
            }
            design_request => {
                // The design's own answer may carry what a move snapped to.
                let design = self.design.request(design_request)?;
                return Ok(AppSnapshot { design, license: self.standing() });
            }
        }
        Ok(self.snapshot())
    }
}

/// A new, empty design with one material to draw in.
pub fn new_design() -> History {
    let mut document = Document::new("Untitled");
    let birch = Material {
        id: MaterialId(document.allocate_id()),
        name: "Birch ply".into(),
        thickness: 3.0,
        kerf: 0.15,
        sheet: SheetSize { width: 600.0, length: 400.0 },
        grain: Grain::None,
        joint_clearance: 0.0,
    };
    document.apply(Edit::add(Item::Material(birch))).expect("the starting material is valid");
    History::new(document)
}

/// Everything the interface needs to draw itself for the open design.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snapshot {
    /// The project file's name without its extension, or the design's own name
    /// if it has never been saved.
    pub name: String,
    /// The project file's full path, if the design has one.
    pub file: Option<String>,
    /// Whether the design differs from what was last saved.
    pub modified: bool,
    /// What Undo and Redo would act on, if anything.
    pub undo: Option<String>,
    pub redo: Option<String>,
    pub display_units: DisplayUnits,
    pub materials: Vec<Material>,
    pub scene: Scene,
    /// The parts as they will be cut, laid out on sheets.
    pub flat: Flat,
    /// What the move just asked for snapped to, if it was a move and it snapped.
    pub snaps: Vec<Snap>,
}

impl History {
    /// Do what the interface asked and report how the design now looks, or
    /// say in a sentence why it was refused.
    pub fn request(&mut self, request: Request) -> Result<Snapshot, String> {
        let mut snaps = Vec::new();
        let done: Result<(), SessionError> = match request {
            Request::Snapshot => Ok(()),
            Request::New => {
                *self = new_design();
                Ok(())
            }
            Request::Open { path } => match History::open(&path) {
                Ok(opened) => {
                    *self = opened;
                    Ok(())
                }
                Err(problem) => Err(file_error("open", &path, problem)),
            },
            Request::Save { path } => self.save_to(&path).map_err(|problem| file_error("save", &path, problem)),
            Request::Export { path, format } => crate::export::write(&flat(self.document()), &path, format)
                .map(|_| ())
                .map_err(|problem| export_error(&path, problem)),
            Request::Undo => {
                self.undo();
                Ok(())
            }
            Request::Redo => {
                self.redo();
                Ok(())
            }
            Request::SetMaterialNumbers { id, thickness, kerf } => {
                self.set_material_numbers(id, thickness, kerf).map_err(Into::into)
            }
            Request::SetMaterialClearance { id, clearance } => {
                self.set_material_clearance(id, clearance).map_err(Into::into)
            }
            Request::SetJoint { a, b, kind, finger_width, finger_count } => {
                self.set_joint(a, b, kind, finger_width, finger_count)
            }
            Request::SetJoints { joints, kind, finger_width, finger_count } => {
                self.set_joints(&joints, kind, finger_width, finger_count)
            }
            Request::SetMaterialSheet { id, width, length } => {
                self.set_material_sheet(id, width, length).map_err(Into::into)
            }
            Request::SetDisplayUnits { units } => self.set_display_units(units).map_err(Into::into),
            Request::AddPanel { a, b, plane } => self.add_panel_on(plane, a, b).map(|_| ()),
            Request::AddBox { a, b, height, floor, raised } => {
                self.add_box(BoxShape { a, b, height, floor, raised }).map(|_| ())
            }
            Request::SetBox { panels, a, b, height, floor, raised, in_drag } => {
                self.set_box(panels, BoxShape { a, b, height, floor, raised }, in_drag)
            }
            Request::SetPanelRect { id, a, b, in_drag } => self.set_panel_rect(id, a, b, in_drag),
            Request::SetPanelSize { id, width, length } => self.set_panel_size(id, width, length),
            Request::MovePanelEdge { id, edge, to, in_drag } => self.move_panel_edge(id, edge, to, in_drag),
            Request::DeletePanel { id } => self.delete_panel(id),
            Request::MovePanel { id, by, snap, in_drag } => {
                let by = match snap {
                    // Only sideways moves snap; a typed distance is taken as given.
                    Some(reach) if reach.is_finite() && reach > 0.0 => {
                        let (snapped, found) = snap_move(self.document(), id, by, &[0, 1], reach);
                        snaps = found;
                        snapped
                    }
                    _ => by,
                };
                self.move_panel(id, by, in_drag)
            }
            Request::CopyPanel { id } => self.copy_panel(id).map(|_| ()),
            // These belong to the app, not to a design; `App::request` answers them.
            Request::EnterLicense { .. } | Request::RemoveLicense => Err(SessionError::NotADesignRequest),
            Request::EndStroke => {
                self.end_stroke();
                Ok(())
            }
            Request::CancelStroke => {
                self.cancel_stroke();
                Ok(())
            }
        };
        done.map(|()| Snapshot { snaps, ..self.snapshot() }).map_err(|problem| problem.to_string())
    }

    pub fn snapshot(&self) -> Snapshot {
        let document = self.document();
        let built = crate::joints::build(document);
        let file_name = self.file().and_then(|f| f.file_stem()).map(|n| n.to_string_lossy().into_owned());
        Snapshot {
            name: file_name.unwrap_or_else(|| document.name.clone()),
            file: self.file().map(|f| f.to_string_lossy().into_owned()),
            modified: self.is_modified(),
            undo: self.next_undo().map(str::to_owned),
            redo: self.next_redo().map(str::to_owned),
            display_units: document.display_units,
            materials: document.materials.clone(),
            scene: scene_of(document, &built),
            flat: flat_of(document, &built),
            snaps: Vec::new(),
        }
    }

    /// Set a material's measured thickness and kerf, in millimeters.
    pub fn set_material_numbers(&mut self, id: MaterialId, thickness: f64, kerf: f64) -> Result<(), EditError> {
        let Some(current) = self.document().material(id) else {
            return Err(EditError::NotFound(ItemId::Material(id)));
        };
        if current.thickness == thickness && current.kerf == kerf {
            return Ok(());
        }
        let label = match (current.thickness != thickness, current.kerf != kerf) {
            (true, false) => "Change thickness",
            (false, true) => "Change kerf",
            _ => "Change material",
        };
        let changed = Material { thickness, kerf, ..current.clone() };
        self.apply(label, Edit::Replace(Item::Material(changed)))
    }

    /// Start drawing a rectangular panel on the ground, with `a` and `b` at
    /// opposite corners. This begins a drag: resizing the new panel with
    /// `in_drag` set folds into the same undo step until the drag ends.
    pub fn add_panel(&mut self, a: [f64; 2], b: [f64; 2]) -> Result<PanelId, SessionError> {
        self.add_panel_on(Plane::ground(), a, b)
    }

    /// Start drawing a rectangular panel on any plane: lying flat, standing
    /// upright, wherever the plane is. `a` and `b` are opposite corners in the
    /// plane's own x and y. Like [`History::add_panel`], this begins a drag.
    pub fn add_panel_on(&mut self, plane: Plane, a: [f64; 2], b: [f64; 2]) -> Result<PanelId, SessionError> {
        let rect = checked(Rect::spanning(a, b))?;
        if !plane.is_sound() {
            return Err(SessionError::BadPlane);
        }
        let material = self.document().materials.first().ok_or(SessionError::NoMaterial)?.id;
        let number = 1 + self
            .document()
            .panels
            .iter()
            .filter_map(|p| p.name.strip_prefix("Panel ")?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);

        let sketch_id = SketchId(self.allocate_id());
        let sides = std::array::from_fn(|_| EntityId(self.allocate_id()));
        let outline = Sketch::rectangle(
            sketch_id,
            format!("Panel {number} outline"),
            plane,
            rect.min,
            rect.width(),
            rect.length(),
            sides,
        );
        let panel = Panel {
            id: PanelId(self.allocate_id()),
            name: format!("Panel {number}"),
            sketch: sketch_id,
            material,
            thickness_side: ThicknessSide::Positive,
        };
        let id = panel.id;
        self.apply_opening_stroke(
            "Draw panel",
            Edit::Group(vec![Edit::add(Item::Sketch(outline)), Edit::add(Item::Panel(panel))]),
            ItemId::Sketch(sketch_id),
        )?;
        Ok(id)
    }

    /// Start drawing an open box of the first material: a floor and four
    /// walls as five ordinary panels, butt-jointed. Returns them in the order
    /// floor, front wall, back wall, left wall, right wall. This begins a drag:
    /// [`History::set_box`] with `in_drag` set folds into the same undo step.
    pub fn add_box(&mut self, shape: BoxShape) -> Result<[PanelId; 5], SessionError> {
        let material = self.document().materials.first().ok_or(SessionError::NoMaterial)?;
        let (material, thickness) = (material.id, material.thickness);
        let parts = crate::boxes::parts(&shape, thickness)?;
        // The first box's panels are plainly named; later boxes are numbered.
        let number = 1 + self
            .document()
            .panels
            .iter()
            .filter_map(|p| match p.name.strip_prefix("Floor")? {
                "" => Some(1),
                rest => rest.trim_start().parse::<u32>().ok(),
            })
            .max()
            .unwrap_or(0);

        let mut edits = Vec::with_capacity(10);
        let mut ids = [PanelId(0); 5];
        let mut key = None;
        for (i, part) in parts.iter().enumerate() {
            let name = if number == 1 { part.name.to_owned() } else { format!("{} {number}", part.name) };
            let sketch_id = SketchId(self.allocate_id());
            let sides = std::array::from_fn(|_| EntityId(self.allocate_id()));
            let outline = Sketch::rectangle(
                sketch_id,
                format!("{name} outline"),
                part.plane,
                part.rect.min,
                part.rect.width(),
                part.rect.length(),
                sides,
            );
            let panel = Panel {
                id: PanelId(self.allocate_id()),
                name,
                sketch: sketch_id,
                material,
                thickness_side: part.side,
            };
            ids[i] = panel.id;
            key.get_or_insert(ItemId::Sketch(sketch_id));
            edits.push(Edit::add(Item::Sketch(outline)));
            edits.push(Edit::add(Item::Panel(panel)));
        }
        self.apply_opening_stroke("Draw box", Edit::Group(edits), key.expect("a box has a floor"))?;
        Ok(ids)
    }

    /// Give a box a new outside shape. `panels` are its five panels as
    /// [`History::add_box`] returned them. Each keeps its id and its edges'
    /// ids. With `in_drag` set this is one moment of a drag.
    pub fn set_box(&mut self, panels: [PanelId; 5], shape: BoxShape, in_drag: bool) -> Result<(), SessionError> {
        let document = self.document();
        let mut sketches = Vec::with_capacity(5);
        for id in panels {
            let panel = document.panel(id).ok_or(SessionError::NoSuchBox)?;
            sketches.push((panel, document.sketch(panel.sketch).ok_or(SessionError::NoSuchBox)?));
        }
        let thickness = document.material(sketches[0].0.material).ok_or(SessionError::NoMaterial)?.thickness;
        let parts = crate::boxes::parts(&shape, thickness)?;
        let key = ItemId::Sketch(sketches[0].1.id);

        let mut edits = Vec::new();
        for ((_, sketch), part) in sketches.iter().zip(&parts) {
            let mut changed = reshaped(sketch, part.rect).ok_or(SessionError::NotRectangular)?;
            changed.plane = part.plane;
            if &changed != *sketch {
                edits.push(Edit::Replace(Item::Sketch(changed)));
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
        if in_drag {
            self.apply_stroke_edit("Resize box", key, Edit::Group(edits))?;
        } else {
            self.apply("Resize box", Edit::Group(edits))?;
        }
        Ok(())
    }

    /// Make a rectangular panel span `a` to `b`. With `in_drag` set, this is one
    /// moment of a drag and the whole drag is a single undo step.
    pub fn set_panel_rect(&mut self, id: PanelId, a: [f64; 2], b: [f64; 2], in_drag: bool) -> Result<(), SessionError> {
        let rect = checked(Rect::spanning(a, b))?;
        self.reshape(id, "Resize panel", in_drag, |_, _| Ok(rect))
    }

    /// Set a rectangular panel's width and length, keeping its lowest corner where it is.
    pub fn set_panel_size(&mut self, id: PanelId, width: f64, length: f64) -> Result<(), SessionError> {
        self.reshape(id, "Resize panel", false, |_, now| {
            checked(Rect { min: now.min, max: [now.min[0] + width, now.min[1] + length] })
        })
    }

    /// Push or pull one edge of a rectangular panel so that it passes through
    /// `to`, a point in the panel's own x and y. The edge stops short of the
    /// opposite edge rather than crossing it.
    pub fn move_panel_edge(&mut self, id: PanelId, edge: EntityId, to: [f64; 2], in_drag: bool) -> Result<(), SessionError> {
        if !(to[0].is_finite() && to[1].is_finite()) {
            return Err(SessionError::TooSmall("size"));
        }
        self.reshape(id, "Push/pull", in_drag, |sketch, now| {
            let side = side_of(sketch, edge).ok_or(SessionError::NoSuchEdge)?;
            let position = match side {
                Side::MinX | Side::MaxX => to[0],
                Side::MinY | Side::MaxY => to[1],
            };
            Ok(now.with_side_at(side, position, SMALLEST_DRAGGED))
        })
    }

    fn reshape(
        &mut self,
        id: PanelId,
        label: &str,
        in_drag: bool,
        target: impl FnOnce(&Sketch, Rect) -> Result<Rect, SessionError>,
    ) -> Result<(), SessionError> {
        let panel = self.document().panel(id).ok_or(SessionError::NoSuchPanel)?;
        let sketch = self.document().sketch(panel.sketch).ok_or(SessionError::NoSuchPanel)?;
        let now = rect_of(sketch).ok_or(SessionError::NotRectangular)?;
        let wanted = target(sketch, now)?;
        if wanted == now {
            return Ok(());
        }
        let changed = reshaped(sketch, wanted).ok_or(SessionError::NotRectangular)?;
        if in_drag {
            self.apply_stroke(label, Item::Sketch(changed))?;
        } else {
            self.apply(label, Edit::Replace(Item::Sketch(changed)))?;
        }
        Ok(())
    }

    /// Set the extra room cut into a material's slots and notches, in millimeters.
    pub fn set_material_clearance(&mut self, id: MaterialId, clearance: f64) -> Result<(), EditError> {
        let Some(current) = self.document().material(id) else {
            return Err(EditError::NotFound(ItemId::Material(id)));
        };
        if current.joint_clearance == clearance {
            return Ok(());
        }
        let changed = Material { joint_clearance: clearance, ..current.clone() };
        self.apply("Change joint clearance", Edit::Replace(Item::Material(changed)))
    }

    /// Choose how two panels that meet are joined: the kind of joint and,
    /// for fingers, a width to aim for or an exact count. `None` leaves either
    /// to the app. The choice is kept in the design and follows the panels.
    pub fn set_joint(
        &mut self,
        a: PanelId,
        b: PanelId,
        kind: JointKind,
        finger_width: Option<f64>,
        finger_count: Option<u32>,
    ) -> Result<(), SessionError> {
        self.choose_joints("Change joint", &[[a, b]], kind, finger_width, finger_count)
    }

    /// Make the same choice for several joints at once, as one undo step.
    /// Each joint is named by its two panels, in either order.
    pub fn set_joints(
        &mut self,
        joints: &[[PanelId; 2]],
        kind: JointKind,
        finger_width: Option<f64>,
        finger_count: Option<u32>,
    ) -> Result<(), SessionError> {
        self.choose_joints("Change joints", joints, kind, finger_width, finger_count)
    }

    fn choose_joints(
        &mut self,
        label: &str,
        joints: &[[PanelId; 2]],
        kind: JointKind,
        finger_width: Option<f64>,
        finger_count: Option<u32>,
    ) -> Result<(), SessionError> {
        let built = crate::joints::build(self.document());
        let mut edits = Vec::new();
        for &[a, b] in joints {
            let met = built
                .joints
                .iter()
                .find(|j| (j.panels == [a, b]) || (j.panels == [b, a]))
                .ok_or(SessionError::NoSuchJoint)?;
            let ends = [0, 1].map(|i| JointEnd { panel: met.panels[i], edge: met.edges[i] });
            match self.document().joint_between(a, b).cloned() {
                Some(old) => {
                    let new = Joint { id: old.id, a: ends[0], b: ends[1], kind, finger_width, finger_count };
                    if new != old {
                        edits.push(Edit::Replace(Item::Joint(new)));
                    }
                }
                None => {
                    let id = JointId(self.allocate_id());
                    edits.push(Edit::add(Item::Joint(Joint { id, a: ends[0], b: ends[1], kind, finger_width, finger_count })));
                }
            }
        }
        match edits.len() {
            0 => Ok(()),
            1 => Ok(self.apply(label, edits.remove(0))?),
            _ => Ok(self.apply(label, Edit::Group(edits))?),
        }
    }

    /// Move a panel through space without turning it. Its joints are worked
    /// out afresh from wherever it ends up.
    pub fn move_panel(&mut self, id: PanelId, by: [f64; 3], in_drag: bool) -> Result<(), SessionError> {
        if !by.iter().all(|v| v.is_finite()) {
            return Err(SessionError::BadMove);
        }
        let panel = self.document().panel(id).ok_or(SessionError::NoSuchPanel)?;
        let sketch = self.document().sketch(panel.sketch).ok_or(SessionError::NoSuchPanel)?;
        if by == [0.0; 3] {
            return Ok(());
        }
        let mut moved = sketch.clone();
        for (at, distance) in moved.plane.origin.iter_mut().zip(by) {
            *at += distance;
        }
        if in_drag {
            self.apply_stroke("Move panel", Item::Sketch(moved))?;
        } else {
            self.apply("Move panel", Edit::Replace(Item::Sketch(moved)))?;
        }
        Ok(())
    }

    /// Make a copy of a panel exactly where the original is, with its own
    /// outline, and return it. This begins a drag on the copy.
    pub fn copy_panel(&mut self, id: PanelId) -> Result<PanelId, SessionError> {
        let panel = self.document().panel(id).ok_or(SessionError::NoSuchPanel)?.clone();
        let mut outline = self.document().sketch(panel.sketch).ok_or(SessionError::NoSuchPanel)?.clone();
        // "Divider" is copied as "Divider 2", then "Divider 3".
        let base = match panel.name.rsplit_once(' ') {
            Some((base, number)) if number.parse::<u32>().is_ok() => base.to_owned(),
            _ => panel.name.clone(),
        };
        let number = 1 + self
            .document()
            .panels
            .iter()
            .filter_map(|p| match p.name.strip_prefix(base.as_str())? {
                "" => Some(1),
                rest => rest.strip_prefix(' ')?.parse::<u32>().ok(),
            })
            .max()
            .unwrap_or(1);
        let name = format!("{base} {number}");

        outline.id = SketchId(self.allocate_id());
        outline.name = format!("{name} outline");
        for entity in &mut outline.entities {
            entity.id = EntityId(self.allocate_id());
        }
        let copy = Panel { id: PanelId(self.allocate_id()), name, sketch: outline.id, ..panel };
        let (copy_id, key) = (copy.id, ItemId::Sketch(outline.id));
        self.apply_opening_stroke(
            "Copy panel",
            Edit::Group(vec![Edit::add(Item::Sketch(outline)), Edit::add(Item::Panel(copy))]),
            key,
        )?;
        Ok(copy_id)
    }

    /// Remove a panel, its outline if nothing else uses it, and anything
    /// chosen for its joints.
    pub fn delete_panel(&mut self, id: PanelId) -> Result<(), SessionError> {
        let panel = self.document().panel(id).ok_or(SessionError::NoSuchPanel)?;
        let sketch = panel.sketch;
        let joints = self.document().joints.iter().filter(|j| j.a.panel == id || j.b.panel == id);
        let mut edits: Vec<Edit> = joints.map(|j| Edit::Remove(ItemId::Joint(j.id))).collect();
        edits.push(Edit::Remove(ItemId::Panel(id)));
        if !self.document().panels.iter().any(|p| p.id != id && p.sketch == sketch) {
            edits.push(Edit::Remove(ItemId::Sketch(sketch)));
        }
        Ok(self.apply("Delete panel", Edit::Group(edits))?)
    }

    /// Set the size of the sheets a material comes in, in millimeters. The flat
    /// parts are laid out again to suit.
    pub fn set_material_sheet(&mut self, id: MaterialId, width: f64, length: f64) -> Result<(), EditError> {
        let Some(current) = self.document().material(id) else {
            return Err(EditError::NotFound(ItemId::Material(id)));
        };
        if current.sheet.width == width && current.sheet.length == length {
            return Ok(());
        }
        let changed = Material { sheet: SheetSize { width, length }, ..current.clone() };
        self.apply("Change sheet size", Edit::Replace(Item::Material(changed)))
    }

    /// Choose how lengths are shown. The design itself does not change size.
    pub fn set_display_units(&mut self, units: DisplayUnits) -> Result<(), EditError> {
        if self.document().display_units == units {
            return Ok(());
        }
        self.apply("Change units", Edit::SetDisplayUnits(units))
    }
}

fn file_error(doing: &'static str, path: &std::path::Path, problem: crate::file::FileError) -> SessionError {
    let file = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
    use std::io::ErrorKind;
    let problem = match &problem {
        crate::file::FileError::Io(e) if e.kind() == ErrorKind::NotFound => "the file or folder was not found".to_owned(),
        crate::file::FileError::Io(e) if e.kind() == ErrorKind::PermissionDenied => "permission was denied".to_owned(),
        other => other.to_string(),
    };
    SessionError::File { doing, file, problem }
}

fn export_error(path: &std::path::Path, problem: crate::export::ExportError) -> SessionError {
    use crate::export::ExportError;
    match problem {
        ExportError::NothingToCut => SessionError::NothingToExport,
        ExportError::Io(e) => file_error("export", path, crate::file::FileError::Io(e)),
    }
}

/// A rectangle a panel may have: real numbers, with some width and some length.
fn checked(rect: Rect) -> Result<Rect, SessionError> {
    let real = rect.min.iter().chain(&rect.max).all(|v| v.is_finite());
    if !real || rect.width() <= 0.0 {
        Err(SessionError::TooSmall("width"))
    } else if rect.length() <= 0.0 {
        Err(SessionError::TooSmall("length"))
    } else {
        Ok(rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ModelError;
    use crate::sample;

    fn open() -> History {
        History::new(sample::one_panel(200.0, 120.0, 3.0, 0.15).unwrap().document().clone())
    }

    #[test]
    fn a_fresh_design_has_nothing_to_undo_and_is_not_modified() {
        let s = open().snapshot();
        assert_eq!(s.name, "Sample panel");
        assert!(!s.modified);
        assert_eq!((s.undo, s.redo), (None, None));
        assert_eq!(s.materials.len(), 1);
        assert_eq!(s.scene.panels[0].thickness, 3.0);
    }

    #[test]
    fn changing_thickness_redraws_the_panel_and_can_be_undone() {
        let mut h = open();
        let id = h.document().materials[0].id;
        for thickness in [0.5, 2.8, 6.0, 18.0] {
            h.set_material_numbers(id, thickness, 0.15).unwrap();
            let s = h.snapshot();
            assert_eq!(s.scene.panels[0].thickness, thickness);
            assert_eq!(s.undo.as_deref(), Some("Change thickness"));
            assert!(s.modified);
            h.undo();
            assert_eq!(h.snapshot().scene.panels[0].thickness, 3.0);
            assert_eq!(h.snapshot().redo.as_deref(), Some("Change thickness"));
            assert!(!h.snapshot().modified);
        }
    }

    #[test]
    fn labels_say_what_changed() {
        let mut h = open();
        let id = h.document().materials[0].id;
        h.set_material_numbers(id, 3.0, 0.2).unwrap();
        assert_eq!(h.next_undo(), Some("Change kerf"));
        h.set_material_numbers(id, 4.0, 0.1).unwrap();
        assert_eq!(h.next_undo(), Some("Change material"));
    }

    #[test]
    fn setting_the_same_values_is_not_an_edit() {
        let mut h = open();
        let id = h.document().materials[0].id;
        h.set_material_numbers(id, 3.0, 0.15).unwrap();
        h.set_display_units(DisplayUnits::Millimeters).unwrap();
        assert!(!h.can_undo());
        assert!(!h.is_modified());
    }

    #[test]
    fn bad_numbers_are_refused_with_a_reason() {
        let mut h = open();
        let id = h.document().materials[0].id;
        for (thickness, kerf) in [(0.0, 0.15), (-3.0, 0.15), (3.0, -0.1), (f64::NAN, 0.15), (3.0, f64::INFINITY)] {
            let problem = h.set_material_numbers(id, thickness, kerf).unwrap_err();
            assert!(matches!(problem, EditError::Invalid(ModelError::BadNumber { .. })), "{thickness}, {kerf}");
        }
        let message = h.set_material_numbers(id, 0.0, 0.15).unwrap_err().to_string();
        assert_eq!(message, "Material thickness must be greater than zero");
        let message = h.set_material_numbers(id, 3.0, -1.0).unwrap_err().to_string();
        assert_eq!(message, "Material kerf must be zero or more");
        assert!(matches!(h.set_material_numbers(MaterialId(99), 3.0, 0.1), Err(EditError::NotFound(_))));
        assert!(!h.can_undo());
    }

    #[test]
    fn switching_units_changes_only_the_display() {
        let mut h = open();
        let before = h.snapshot().scene;
        h.set_display_units(DisplayUnits::Inches).unwrap();
        let s = h.snapshot();
        assert_eq!(s.display_units, DisplayUnits::Inches);
        assert_eq!(s.scene, before);
        assert_eq!(s.undo.as_deref(), Some("Change units"));
    }

    fn size(h: &History, id: PanelId) -> [f64; 2] {
        h.snapshot().scene.panels.iter().find(|p| p.id == id).unwrap().size
    }

    #[test]
    fn a_new_design_is_empty_with_one_material() {
        let s = new_design().snapshot();
        assert_eq!(s.name, "Untitled");
        assert!(s.scene.panels.is_empty() && !s.modified && s.undo.is_none());
        assert_eq!(s.materials[0].name, "Birch ply");
    }

    #[test]
    fn drawing_a_panel_by_dragging_is_one_undo_step() {
        let mut h = new_design();
        let id = h.add_panel([10.0, 10.0], [12.0, 12.0]).unwrap();
        for corner in [[40.0, 30.0], [90.0, 55.0], [210.0, 130.0]] {
            h.set_panel_rect(id, [10.0, 10.0], corner, true).unwrap();
        }
        h.end_stroke();
        assert_eq!(size(&h, id), [200.0, 120.0]);
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Draw panel"]);
        h.undo();
        assert!(h.snapshot().scene.panels.is_empty());
        h.redo();
        assert_eq!(size(&h, id), [200.0, 120.0]);
    }

    #[test]
    fn a_panel_can_be_dragged_out_in_any_direction() {
        for b in [[50.0, 30.0], [-50.0, 30.0], [-50.0, -30.0], [50.0, -30.0]] {
            let mut h = new_design();
            let id = h.add_panel([0.0, 0.0], b).unwrap();
            let p = h.snapshot().scene.panels[0].clone();
            assert_eq!(p.size, [50.0, 30.0]);
            assert!(crate::outline::signed_area(&p.outline) > 0.0, "{b:?} is not counter-clockwise");
            assert_eq!(p.id, id);
        }
    }

    #[test]
    fn escaping_a_drag_removes_the_half_drawn_panel() {
        let mut h = new_design();
        let id = h.add_panel([0.0, 0.0], [5.0, 5.0]).unwrap();
        h.set_panel_rect(id, [0.0, 0.0], [80.0, 40.0], true).unwrap();
        assert!(h.cancel_stroke());
        assert!(h.snapshot().scene.panels.is_empty());
        assert!(!h.can_undo() && !h.can_redo() && !h.is_modified());
    }

    #[test]
    fn panels_are_numbered_as_they_are_drawn() {
        let mut h = new_design();
        let first = h.add_panel([0.0, 0.0], [10.0, 10.0]).unwrap();
        h.add_panel([20.0, 0.0], [30.0, 10.0]).unwrap();
        h.delete_panel(first).unwrap();
        h.add_panel([40.0, 0.0], [50.0, 10.0]).unwrap();
        let names: Vec<String> = h.document().panels.iter().map(|p| p.name.clone()).collect();
        assert_eq!(names, ["Panel 2", "Panel 3"]);
    }

    #[test]
    fn typing_a_size_keeps_the_corner_and_the_edge_ids() {
        let mut h = new_design();
        let id = h.add_panel([10.0, 20.0], [60.0, 50.0]).unwrap();
        h.end_stroke();
        let edges_before: Vec<EntityId> = h.snapshot().scene.panels[0].edges.iter().map(|e| e.id).collect();
        for (w, d) in [(200.0, 120.0), (0.5, 0.5), (25.4, 1219.2), (3.0, 3.0)] {
            h.set_panel_size(id, w, d).unwrap();
            let p = h.snapshot().scene.panels[0].clone();
            assert!((p.size[0] - w).abs() < 1e-9 && (p.size[1] - d).abs() < 1e-9, "{w} × {d}");
            assert_eq!(p.outline[0], [10.0, 20.0]);
            assert_eq!(p.edges.iter().map(|e| e.id).collect::<Vec<_>>(), edges_before);
        }
        assert_eq!(h.next_undo(), Some("Resize panel"));
        // Draw, then four resizes.
        assert_eq!(h.undo_labels().count(), 5);
    }

    #[test]
    fn sizes_that_are_not_positive_numbers_are_refused_plainly() {
        let mut h = new_design();
        let id = h.add_panel([0.0, 0.0], [50.0, 30.0]).unwrap();
        h.end_stroke();
        for (w, d, message) in [
            (0.0, 30.0, "Panel width must be greater than zero"),
            (-5.0, 30.0, "Panel width must be greater than zero"),
            (50.0, 0.0, "Panel length must be greater than zero"),
            (f64::NAN, 30.0, "Panel width must be greater than zero"),
            (50.0, f64::INFINITY, "Panel width must be greater than zero"),
        ] {
            assert_eq!(h.set_panel_size(id, w, d).unwrap_err().to_string(), message, "{w} × {d}");
        }
        assert_eq!(size(&h, id), [50.0, 30.0]);
        assert!(matches!(h.add_panel([5.0, 5.0], [5.0, 9.0]), Err(SessionError::TooSmall("width"))));
        assert!(matches!(h.set_panel_size(PanelId(999), 1.0, 1.0), Err(SessionError::NoSuchPanel)));
        assert_eq!(h.undo_labels().count(), 1);
    }

    #[test]
    fn push_pull_moves_one_edge_and_is_one_undo_step() {
        let mut h = new_design();
        let id = h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        h.end_stroke();
        let edges = h.snapshot().scene.panels[0].edges.clone();
        // Edges run bottom, right, top, left.
        let (bottom, right, top, left) = (edges[0].id, edges[1].id, edges[2].id, edges[3].id);

        for x in [210.0, 230.0, 260.0] {
            h.move_panel_edge(id, right, [x, 999.0], true).unwrap();
        }
        h.end_stroke();
        assert_eq!(size(&h, id), [260.0, 120.0]);
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Draw panel", "Push/pull"]);

        h.move_panel_edge(id, left, [-40.0, 0.0], false).unwrap();
        h.move_panel_edge(id, top, [0.0, 100.0], false).unwrap();
        h.move_panel_edge(id, bottom, [0.0, 20.0], false).unwrap();
        let p = h.snapshot().scene.panels[0].clone();
        assert_eq!(p.size, [300.0, 80.0]);
        assert_eq!(p.outline[0], [-40.0, 20.0]);

        for _ in 0..3 {
            h.undo();
        }
        assert_eq!(size(&h, id), [260.0, 120.0]);
        h.undo();
        assert_eq!(size(&h, id), [200.0, 120.0]);
    }

    #[test]
    fn an_edge_pulled_past_the_far_side_stops_just_short() {
        let mut h = new_design();
        let id = h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        h.end_stroke();
        let edges = h.snapshot().scene.panels[0].edges.clone();
        h.move_panel_edge(id, edges[1].id, [-500.0, 0.0], true).unwrap();
        assert_eq!(size(&h, id), [SMALLEST_DRAGGED, 120.0]);
        h.move_panel_edge(id, edges[2].id, [0.0, -500.0], true).unwrap();
        assert_eq!(size(&h, id), [SMALLEST_DRAGGED, SMALLEST_DRAGGED]);
        assert!(matches!(h.move_panel_edge(id, EntityId(999), [0.0, 0.0], true), Err(SessionError::NoSuchEdge)));
    }

    #[test]
    fn an_edge_drag_that_goes_nowhere_is_not_an_edit() {
        let mut h = new_design();
        let id = h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        h.end_stroke();
        let right = h.snapshot().scene.panels[0].edges[1].id;
        h.move_panel_edge(id, right, [200.0, 60.0], true).unwrap();
        h.end_stroke();
        assert_eq!(h.undo_labels().count(), 1);
    }

    #[test]
    fn deleting_a_panel_takes_its_outline_and_comes_back_whole() {
        let mut h = new_design();
        let id = h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        h.end_stroke();
        let before = h.document().clone();
        h.delete_panel(id).unwrap();
        assert!(h.document().panels.is_empty() && h.document().sketches.is_empty());
        assert_eq!(h.next_undo(), Some("Delete panel"));
        h.undo();
        assert_eq!(h.document(), &before);
        assert!(matches!(h.delete_panel(PanelId(999)), Err(SessionError::NoSuchPanel)));
    }

    #[test]
    fn a_design_built_by_dragging_saves_and_reopens() {
        let mut h = new_design();
        let id = h.add_panel([0.0, 0.0], [10.0, 10.0]).unwrap();
        h.set_panel_rect(id, [0.0, 0.0], [203.2, 127.0], true).unwrap();
        h.end_stroke();
        let text = crate::file::to_json(h.document()).unwrap();
        assert_eq!(&crate::file::from_json(&text).unwrap(), h.document());
    }

    #[test]
    fn a_panel_can_be_drawn_standing_upright_facing_either_way() {
        // Facing the front, 40 mm back: its width runs along X and its length runs up.
        let mut h = new_design();
        let id = h.add_panel_on(Plane::facing_front(40.0), [10.0, 0.0], [210.0, 80.0]).unwrap();
        h.end_stroke();
        let p = h.snapshot().scene.panels[0].clone();
        assert_eq!((p.id, p.size, p.rectangular), (id, [200.0, 80.0], true));
        assert_eq!((p.origin, p.x_axis, p.y_axis, p.normal), ([0.0, 40.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]));
        assert_eq!(p.outline, [[10.0, 0.0], [210.0, 0.0], [210.0, 80.0], [10.0, 80.0]]);

        // Facing the side, 25 mm along: its width runs along Y.
        let mut h = new_design();
        h.add_panel_on(Plane::facing_side(25.0), [0.0, 0.0], [120.0, 60.0]).unwrap();
        let p = h.snapshot().scene.panels[0].clone();
        assert_eq!((p.origin, p.x_axis, p.normal), ([25.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]));
        assert_eq!(p.size, [120.0, 60.0]);
    }

    #[test]
    fn an_upright_panel_is_resized_typed_and_undone_like_a_flat_one() {
        for plane in [Plane::facing_front(0.0), Plane::facing_side(-30.0)] {
            let mut h = new_design();
            let id = h.add_panel_on(plane, [0.0, 0.0], [5.0, 5.0]).unwrap();
            h.set_panel_rect(id, [0.0, 0.0], [200.0, 80.0], true).unwrap();
            h.end_stroke();
            assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Draw panel"]);

            // Pull the top edge up, then type a size.
            let top = h.snapshot().scene.panels[0].edges[2].id;
            h.move_panel_edge(id, top, [0.0, 95.0], true).unwrap();
            h.end_stroke();
            assert_eq!(size(&h, id), [200.0, 95.0]);
            h.set_panel_size(id, 150.0, 60.0).unwrap();
            assert_eq!(size(&h, id), [150.0, 60.0]);
            // It stays on its plane throughout.
            assert_eq!(h.document().sketches[0].plane, plane);
            h.undo();
            h.undo();
            assert_eq!(size(&h, id), [200.0, 80.0]);
        }
    }

    #[test]
    fn however_a_panel_sits_it_is_cut_the_same() {
        let cut = |plane: Plane| {
            let mut h = new_design();
            h.add_panel_on(plane, [0.0, 0.0], [200.0, 80.0]).unwrap();
            h.snapshot().flat
        };
        let flat = cut(Plane::ground());
        assert_eq!(flat.sheets[0].parts[0].size, [200.0, 80.0]);
        assert_eq!(cut(Plane::facing_front(55.0)), flat);
        assert_eq!(cut(Plane::facing_side(-12.5)), flat);
    }

    #[test]
    fn flat_and_upright_panels_share_a_design_and_are_told_apart() {
        let mut h = new_design();
        let floor = h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        h.end_stroke();
        let back = h.add_panel_on(Plane::facing_front(120.0), [0.0, 0.0], [200.0, 80.0]).unwrap();
        h.end_stroke();
        let side = h.add_panel_on(Plane::facing_side(0.0), [0.0, 0.0], [120.0, 80.0]).unwrap();
        h.end_stroke();
        let s = h.snapshot();
        assert_eq!(s.scene.panels.iter().map(|p| p.id).collect::<Vec<_>>(), [floor, back, side]);
        assert_eq!(s.scene.panels.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Panel 1", "Panel 2", "Panel 3"]);
        assert_eq!(s.flat.sheets[0].parts.len(), 3);
        // Deleting one leaves the others where they were.
        h.delete_panel(back).unwrap();
        let after = h.snapshot().scene;
        assert_eq!(after.panels.len(), 2);
        assert_eq!(after.panels[1], s.scene.panels[2]);
        let text = crate::file::to_json(h.document()).unwrap();
        assert_eq!(&crate::file::from_json(&text).unwrap(), h.document());
    }

    #[test]
    fn a_plane_that_is_not_square_is_refused_and_nothing_is_added() {
        let mut h = new_design();
        let skewed = Plane { origin: [0.0; 3], x_axis: [1.0, 0.0, 0.0], y_axis: [0.6, 0.8, 0.0] };
        let long = Plane { origin: [0.0; 3], x_axis: [2.0, 0.0, 0.0], y_axis: [0.0, 0.0, 1.0] };
        let unreal = Plane { origin: [f64::NAN, 0.0, 0.0], ..Plane::ground() };
        for plane in [skewed, long, unreal] {
            let refusal = h.add_panel_on(plane, [0.0, 0.0], [50.0, 30.0]).unwrap_err();
            assert_eq!(refusal.to_string(), "A panel must lie on a flat plane with square axes");
        }
        assert!(h.document().panels.is_empty() && h.document().sketches.is_empty() && !h.can_undo());
    }

    #[test]
    fn a_request_names_the_plane_and_the_ground_is_assumed_without_one() {
        let mut h = new_design();
        let s = h
            .request(serde_json::from_str(r#"{"command":"add_panel","args":{"a":[0,0],"b":[200,80],"plane":{"origin":[0,30,0],"x_axis":[1,0,0],"y_axis":[0,0,1]}}}"#).unwrap())
            .unwrap();
        assert_eq!(s.scene.panels[0].normal, [0.0, -1.0, 0.0]);
        assert_eq!(s.scene.panels[0].origin, [0.0, 30.0, 0.0]);
        h.request(Request::EndStroke).unwrap();
        let s = h.request(serde_json::from_str(r#"{"command":"add_panel","args":{"a":[0,0],"b":[20,10]}}"#).unwrap()).unwrap();
        assert_eq!(s.scene.panels[1].normal, [0.0, 0.0, 1.0]);
    }

    fn tray(floor: FloorFit) -> BoxShape {
        BoxShape { a: [0.0, 0.0], b: [200.0, 120.0], height: 80.0, floor, raised: 0.0 }
    }

    #[test]
    fn a_box_is_five_named_panels_drawn_in_one_undo_step() {
        let mut h = new_design();
        let ids = h.add_box(BoxShape { height: 20.0, ..tray(FloorFit::Under) }).unwrap();
        for height in [35.0, 60.0, 80.0] {
            h.set_box(ids, BoxShape { height, ..tray(FloorFit::Under) }, true).unwrap();
        }
        h.end_stroke();
        let s = h.snapshot();
        let names: Vec<&str> = s.scene.panels.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Floor", "Front wall", "Back wall", "Left wall", "Right wall"]);
        assert_eq!(s.scene.panels.iter().map(|p| p.id).collect::<Vec<_>>(), ids);
        let sizes: Vec<[f64; 2]> = s.scene.panels.iter().map(|p| p.size).collect();
        assert_eq!(sizes, [[200.0, 120.0], [200.0, 77.0], [200.0, 77.0], [114.0, 77.0], [114.0, 77.0]]);
        assert!(s.scene.panels.iter().all(|p| p.rectangular && p.problem.is_none()));
        assert_eq!(s.flat.sheets.iter().map(|sheet| sheet.parts.len()).sum::<usize>(), 5);
        assert!(s.flat.warnings.is_empty());
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Draw box"]);
        h.undo();
        assert!(h.document().panels.is_empty() && h.document().sketches.is_empty());
        h.redo();
        assert_eq!(h.snapshot().scene, s.scene);
        let text = crate::file::to_json(h.document()).unwrap();
        assert_eq!(&crate::file::from_json(&text).unwrap(), h.document());
    }

    #[test]
    fn the_walls_thicken_inward_from_the_box_outside() {
        let mut h = new_design();
        h.add_box(tray(FloorFit::Under)).unwrap();
        let panels = h.snapshot().scene.panels;
        // Each wall's lower face and the way it thickens, in space.
        let front = &panels[1];
        assert_eq!((front.origin, front.normal), ([0.0, 3.0, 0.0], [0.0, -1.0, 0.0]));
        let back = &panels[2];
        assert_eq!((back.origin, back.normal), ([0.0, 120.0, 0.0], [0.0, -1.0, 0.0]));
        let left = &panels[3];
        assert_eq!((left.origin, left.normal), ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
        let right = &panels[4];
        assert_eq!((right.origin, right.normal), ([197.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
    }

    #[test]
    fn reshaping_a_box_keeps_every_panel_and_edge_id() {
        let mut h = new_design();
        let ids = h.add_box(tray(FloorFit::Under)).unwrap();
        h.end_stroke();
        let before = h.snapshot().scene;
        let moved = BoxShape { a: [10.0, 5.0], b: [310.0, 155.0], height: 40.0, floor: FloorFit::Inside, raised: 6.0 };
        h.set_box(ids, moved, false).unwrap();
        let after = h.snapshot().scene;
        for (old, new) in before.panels.iter().zip(&after.panels) {
            assert_eq!(old.id, new.id);
            assert_eq!(old.edges.iter().map(|e| e.id).collect::<Vec<_>>(), new.edges.iter().map(|e| e.id).collect::<Vec<_>>());
        }
        assert_eq!(after.panels[0].size, [294.0, 144.0]);
        assert_eq!(after.panels[0].origin, [0.0, 0.0, 6.0]);
        assert_eq!(after.panels[1].size, [300.0, 40.0]);
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Draw box", "Resize box"]);
        // The same shape again is not an edit.
        h.set_box(ids, moved, false).unwrap();
        assert_eq!(h.undo_labels().count(), 2);
        h.undo();
        assert_eq!(h.snapshot().scene, before);
    }

    #[test]
    fn a_box_follows_the_material_thickness_when_it_is_made() {
        for thickness in [1.5, 3.0, 6.0, 12.0] {
            let mut h = new_design();
            let material = h.document().materials[0].id;
            h.set_material_numbers(material, thickness, 0.15).unwrap();
            h.add_box(tray(FloorFit::Under)).unwrap();
            let panels = h.snapshot().scene.panels;
            assert_eq!(panels[1].size, [200.0, 80.0 - thickness]);
            assert_eq!(panels[3].size, [120.0 - 2.0 * thickness, 80.0 - thickness]);
        }
    }

    #[test]
    fn a_second_box_is_numbered_and_a_bad_box_changes_nothing() {
        let mut h = new_design();
        h.add_box(tray(FloorFit::Under)).unwrap();
        h.end_stroke();
        let ids = h.add_box(BoxShape { a: [300.0, 0.0], b: [400.0, 80.0], ..tray(FloorFit::Inside) }).unwrap();
        h.end_stroke();
        assert_eq!(h.document().panel(ids[0]).unwrap().name, "Floor 2");
        assert_eq!(h.document().panel(ids[4]).unwrap().name, "Right wall 2");

        let before = h.document().clone();
        let small = BoxShape { a: [0.0, 0.0], b: [5.0, 50.0], ..tray(FloorFit::Under) };
        assert_eq!(h.add_box(small).unwrap_err().to_string(), "Box width must be more than twice the material thickness");
        assert_eq!(h.set_box(ids, BoxShape { height: 2.0, ..tray(FloorFit::Under) }, true).unwrap_err().to_string(), "Box height must be more than the material thickness");
        let mut gone = ids;
        gone[2] = PanelId(9999);
        assert_eq!(h.set_box(gone, tray(FloorFit::Under), true).unwrap_err().to_string(), "That box no longer exists");
        assert_eq!(h.document().panels, before.panels);
        assert_eq!(h.document().sketches, before.sketches);
    }

    #[test]
    fn box_requests_arrive_as_json() {
        let mut h = new_design();
        let s = h.request(serde_json::from_str(r#"{"command":"add_box","args":{"a":[0,0],"b":[200,120],"height":50}}"#).unwrap()).unwrap();
        let ids: Vec<String> = s.scene.panels.iter().map(|p| p.id.to_string()).collect();
        assert_eq!(s.scene.panels[0].size, [200.0, 120.0]);
        let set = format!(r#"{{"command":"set_box","args":{{"panels":[{}],"a":[0,0],"b":[200,120],"height":80,"floor":"inside","raised":6,"in_drag":true}}}}"#, ids.join(","));
        let s = h.request(serde_json::from_str(&set).unwrap()).unwrap();
        assert_eq!(s.scene.panels[0].size, [194.0, 114.0]);
        assert_eq!(s.scene.panels[1].size, [200.0, 80.0]);
        assert_eq!(s.undo.as_deref(), Some("Draw box"));
        assert!(h.cancel_stroke());
        assert!(h.snapshot().scene.panels.is_empty());
    }

    #[test]
    fn a_panel_is_moved_by_dragging_or_by_a_typed_distance() {
        let mut h = new_design();
        let id = h.add_panel_on(Plane::facing_side(20.0), [0.0, 0.0], [120.0, 80.0]).unwrap();
        h.end_stroke();
        let before = h.snapshot().scene.panels[0].clone();
        for by in [[5.0, 0.0, 0.0], [10.0, 4.0, 0.0], [25.0, 6.0, 0.0]] {
            h.move_panel(id, by, true).unwrap();
        }
        h.end_stroke();
        let after = h.snapshot().scene.panels[0].clone();
        assert_eq!(after.origin, [60.0, 10.0, 0.0]);
        // Only where it is has changed.
        assert_eq!((after.size, after.normal, after.outline.clone()), (before.size, before.normal, before.outline.clone()));
        assert_eq!(after.edges, before.edges);
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Draw panel", "Move panel"]);
        // A typed distance is its own step, and can go up.
        h.move_panel(id, [0.0, 0.0, 12.5], false).unwrap();
        assert_eq!(h.snapshot().scene.panels[0].origin, [60.0, 10.0, 12.5]);
        h.move_panel(id, [0.0; 3], false).unwrap();
        assert_eq!(h.undo_labels().count(), 3, "a move of nothing is not an edit");
        h.undo();
        h.undo();
        assert_eq!(h.snapshot().scene.panels[0], before);
        assert_eq!(h.move_panel(id, [f64::NAN, 0.0, 0.0], false).unwrap_err().to_string(), "Move distance must be a number");
        assert!(matches!(h.move_panel(PanelId(999), [1.0, 0.0, 0.0], false), Err(SessionError::NoSuchPanel)));
    }

    #[test]
    fn moving_a_wall_away_undoes_its_joints_and_moving_it_back_restores_them() {
        let mut h = new_design();
        let ids = h.add_box(tray(FloorFit::Under)).unwrap();
        h.end_stroke();
        let jointed = h.snapshot().scene;
        assert_eq!(jointed.joints.len(), 8);
        h.move_panel(ids[1], [0.0, -50.0, 0.0], false).unwrap();
        let apart = h.snapshot().scene;
        assert_eq!(apart.joints.len(), 5);
        // The front wall is a plain rectangle again, and the floor's front edge has no notches.
        assert_eq!(apart.panels[1].outline.len(), 4);
        assert!(apart.panels[0].outline.len() < jointed.panels[0].outline.len());
        h.move_panel(ids[1], [0.0, 50.0, 0.0], false).unwrap();
        assert_eq!(h.snapshot().scene, jointed);
    }

    #[test]
    fn a_copy_is_its_own_panel_and_copying_then_dragging_is_one_undo_step() {
        let mut h = new_design();
        let first = h.add_panel_on(Plane::facing_front(30.0), [0.0, 0.0], [100.0, 40.0]).unwrap();
        h.end_stroke();
        let copy = h.copy_panel(first).unwrap();
        h.move_panel(copy, [0.0, 20.0, 0.0], true).unwrap();
        h.move_panel(copy, [0.0, 20.0, 0.0], true).unwrap();
        h.end_stroke();
        let s = h.snapshot();
        assert_eq!(s.scene.panels.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Panel 1", "Panel 2"]);
        assert_eq!(s.scene.panels[1].origin, [0.0, 70.0, 0.0]);
        assert_eq!(s.scene.panels[0].origin, [0.0, 30.0, 0.0]);
        assert_eq!(s.scene.panels[1].size, [100.0, 40.0]);
        // Nothing is shared: every id is new.
        let (a, b) = (&h.document().panels[0], &h.document().panels[1]);
        assert_ne!(a.sketch, b.sketch);
        let ids = |i: usize| h.document().sketches[i].entities.iter().map(|e| e.id).collect::<Vec<_>>();
        assert!(ids(0).iter().all(|id| !ids(1).contains(id)));
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Draw panel", "Copy panel"]);
        // Resizing the copy leaves the original alone.
        h.set_panel_size(copy, 60.0, 40.0).unwrap();
        assert_eq!(h.snapshot().scene.panels[0].size, [100.0, 40.0]);
        h.undo();
        h.undo();
        assert_eq!(h.document().panels.len(), 1);
        // A copy that is never moved can be given up.
        h.copy_panel(first).unwrap();
        assert!(h.cancel_stroke());
        assert_eq!((h.document().panels.len(), h.can_redo()), (1, false));
        // Names count up from whatever is there.
        let mut b = new_design();
        let ids = b.add_box(tray(FloorFit::Under)).unwrap();
        b.end_stroke();
        for expected in ["Left wall 2", "Left wall 3"] {
            let id = b.copy_panel(ids[3]).unwrap();
            b.end_stroke();
            assert_eq!(b.document().panel(id).unwrap().name, expected);
        }
    }

    #[test]
    fn a_move_request_can_snap_and_says_what_it_snapped_to() {
        let mut h = new_design();
        h.add_box(tray(FloorFit::Under)).unwrap();
        h.end_stroke();
        let loose = h.add_panel_on(Plane::facing_front(50.0), [300.0, 0.0], [400.0, 40.0]).unwrap();
        h.end_stroke();
        let ask = |h: &mut History, snap: &str| {
            let json = format!(r#"{{"command":"move_panel","args":{{"id":{loose},"by":[-98,0,0],{snap}"in_drag":false}}}}"#);
            h.request(serde_json::from_str(&json).unwrap()).unwrap()
        };
        let s = ask(&mut h, r#""snap":3,"#);
        assert_eq!(s.scene.panels[5].origin, [-100.0, 50.0, 0.0], "it was nudged the last 2 mm");
        assert_eq!(serde_json::to_value(&s.snaps).unwrap(), serde_json::json!([{ "axis": 0, "alignment": "touching", "panel": s.scene.panels[0].id, "name": "Floor" }]));
        // The next request says nothing of it.
        assert!(h.request(Request::Undo).unwrap().snaps.is_empty());
        let s = ask(&mut h, "");
        assert_eq!(s.scene.panels[5].origin, [-98.0, 50.0, 0.0]);
        assert!(s.snaps.is_empty());
    }

    #[test]
    fn requests_arrive_as_json_and_answer_with_a_snapshot() {
        let mut h = new_design();
        let mut ask = |json: &str| h.request(serde_json::from_str(json).unwrap());

        let s = ask(r#"{"command":"add_panel","args":{"a":[0,0],"b":[20,10]}}"#).unwrap();
        let (id, edge) = (s.scene.panels[0].id, s.scene.panels[0].edges[1].id);
        let s = ask(&format!(r#"{{"command":"set_panel_rect","args":{{"id":{id},"a":[0,0],"b":[200,120],"in_drag":true}}}}"#)).unwrap();
        assert_eq!(s.scene.panels[0].size, [200.0, 120.0]);
        ask(r#"{"command":"end_stroke"}"#).unwrap();
        let s = ask(&format!(r#"{{"command":"move_panel_edge","args":{{"id":{id},"edge":{edge},"to":[250,0],"in_drag":false}}}}"#)).unwrap();
        assert_eq!(s.scene.panels[0].size, [250.0, 120.0]);
        let s = ask(&format!(r#"{{"command":"set_panel_size","args":{{"id":{id},"width":80,"length":40}}}}"#)).unwrap();
        assert_eq!((s.scene.panels[0].size, s.undo.as_deref()), ([80.0, 40.0], Some("Resize panel")));
        let s = ask(r#"{"command":"set_display_units","args":{"units":"in"}}"#).unwrap();
        assert_eq!(s.display_units, DisplayUnits::Inches);
        let material = s.materials[0].id;
        let s = ask(&format!(r#"{{"command":"set_material_numbers","args":{{"id":{material},"thickness":6,"kerf":0.2}}}}"#)).unwrap();
        assert_eq!(s.scene.panels[0].thickness, 6.0);
        let s = ask(r#"{"command":"undo"}"#).unwrap();
        assert_eq!((s.scene.panels[0].thickness, s.redo.as_deref()), (3.0, Some("Change material")));
        let s = ask(r#"{"command":"redo"}"#).unwrap();
        assert_eq!(s.scene.panels[0].thickness, 6.0);
        let s = ask(&format!(r#"{{"command":"delete_panel","args":{{"id":{id}}}}}"#)).unwrap();
        assert!(s.scene.panels.is_empty());
        assert_eq!(ask(r#"{"command":"snapshot"}"#).unwrap(), s);
        assert_eq!(ask(r#"{"command":"cancel_stroke"}"#).unwrap(), s);

        let refusal = ask(&format!(r#"{{"command":"set_material_numbers","args":{{"id":{material},"thickness":0,"kerf":0.2}}}}"#));
        assert_eq!(refusal.unwrap_err(), "Material thickness must be greater than zero");
        assert!(serde_json::from_str::<Request>(r#"{"command":"format_disk"}"#).is_err());
    }

    fn temp(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("boxcad-session-tests-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder.join(name)
    }

    #[test]
    fn a_design_is_saved_reopened_and_started_afresh() {
        let path = temp("Keepsake box.boxcad");
        let request = |command: &str| {
            let path = serde_json::to_string(&path).unwrap();
            serde_json::from_str::<Request>(&format!(r#"{{"command":"{command}","args":{{"path":{path}}}}}"#)).unwrap()
        };

        let mut h = new_design();
        let id = h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        h.end_stroke();
        let s = h.snapshot();
        assert_eq!((s.name.as_str(), s.file, s.modified), ("Untitled", None, true));

        let s = h.request(request("save")).unwrap();
        assert_eq!(s.name, "Keepsake box");
        assert_eq!(s.file.as_deref(), path.to_str());
        assert!(!s.modified);
        assert_eq!(s.undo.as_deref(), Some("Draw panel"), "saving keeps the undo history");

        // Edit, then undo back to what was saved.
        h.set_panel_size(id, 50.0, 50.0).unwrap();
        assert!(h.snapshot().modified);
        h.undo();
        assert!(!h.snapshot().modified);

        // A different session opens the same file and finds the same design.
        let mut other = new_design();
        let s = other.request(request("open")).unwrap();
        assert_eq!((s.name.as_str(), s.modified, s.undo), ("Keepsake box", false, None));
        assert_eq!(s.scene, h.snapshot().scene);
        assert_eq!(other.document(), h.document());

        let s = other.request(Request::New).unwrap();
        assert_eq!((s.name.as_str(), s.file, s.modified), ("Untitled", None, false));
        assert!(s.scene.panels.is_empty());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_opened_leaves_the_open_design_alone() {
        let mut h = new_design();
        h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        h.end_stroke();
        let before = h.snapshot();

        let missing = temp("missing.boxcad");
        let refusal = h.request(Request::Open { path: missing }).unwrap_err();
        assert_eq!(refusal, "Could not open \"missing.boxcad\": the file or folder was not found");

        let wrong = temp("notes.boxcad");
        std::fs::write(&wrong, "{\"shopping\": [\"plywood\"]}").unwrap();
        let refusal = h.request(Request::Open { path: wrong.clone() }).unwrap_err();
        assert!(refusal.ends_with("this is not a Box CAD project file"), "{refusal}");
        std::fs::remove_file(&wrong).unwrap();

        let nowhere = temp("no-such-folder").join("box.boxcad");
        let refusal = h.request(Request::Save { path: nowhere }).unwrap_err();
        assert_eq!(refusal, "Could not save \"box.boxcad\": the file or folder was not found");

        assert_eq!(h.snapshot(), before);
    }

    #[test]
    fn exporting_writes_a_file_and_changes_nothing_in_the_design() {
        let mut h = new_design();
        let path = temp("lid.svg");
        let request = |format: &str| {
            let path = serde_json::to_string(&path).unwrap();
            serde_json::from_str::<Request>(&format!(r#"{{"command":"export","args":{{"path":{path},"format":"{format}"}}}}"#)).unwrap()
        };
        assert_eq!(h.request(request("svg")).unwrap_err(), "Draw a panel before exporting");

        h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        h.end_stroke();
        let before = h.snapshot();
        assert_eq!(before.flat.sheets[0].parts[0].size, [200.0, 120.0]);
        assert_eq!(h.request(request("svg")).unwrap(), before);
        assert!(std::fs::read_to_string(&path).unwrap().contains("<svg"));
        h.request(request("lbrn2")).unwrap();
        assert!(std::fs::read_to_string(path.with_extension("lbrn2")).unwrap().contains("<LightBurnProject"));
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(path.with_extension("lbrn2")).unwrap();
    }

    #[test]
    fn changing_the_sheet_size_lays_the_parts_out_again() {
        let mut h = new_design();
        let material = h.document().materials[0].id;
        h.add_panel([0.0, 0.0], [700.0, 100.0]).unwrap();
        h.end_stroke();
        assert!(h.snapshot().flat.sheets[0].parts[0].oversized);

        let request = format!(r#"{{"command":"set_material_sheet","args":{{"id":{material},"width":1200,"length":600}}}}"#);
        let s = h.request(serde_json::from_str(&request).unwrap()).unwrap();
        assert_eq!((s.flat.sheets[0].width, s.flat.sheets[0].length), (1200.0, 600.0));
        assert!(!s.flat.sheets[0].parts[0].oversized && s.flat.warnings.is_empty());
        assert_eq!(s.undo.as_deref(), Some("Change sheet size"));

        assert_eq!(h.set_material_sheet(material, 0.0, 600.0).unwrap_err().to_string(), "Sheet width must be greater than zero");
        assert_eq!(h.set_material_sheet(material, 1200.0, -1.0).unwrap_err().to_string(), "Sheet length must be greater than zero");
        h.set_material_sheet(material, 1200.0, 600.0).unwrap();
        assert_eq!(h.undo_labels().count(), 2, "setting the same size is not an edit");
        h.undo();
        assert!(h.snapshot().flat.sheets[0].parts[0].oversized);
    }

    fn clock() -> Date {
        "2026-12-10".parse().unwrap()
    }

    fn app_first_run_on(first_run: &str, seller: &crate::license::testing::Seller) -> App {
        let license = LicenseStore::open(None, &[&seller.public_key()], first_run.parse().unwrap());
        App::with(license, clock, "2026-11-28".parse().unwrap())
    }

    fn export_to(path: &std::path::Path) -> Request {
        Request::Export { path: path.to_owned(), format: Format::Svg }
    }

    #[test]
    fn the_app_exports_during_the_trial_and_locks_only_export_after_it() {
        let seller = crate::license::testing::Seller::new();
        let path = temp("trial.svg");

        let mut trial = app_first_run_on("2026-12-01", &seller);
        let s = trial.request(Request::AddPanel { a: [0.0, 0.0], b: [100.0, 60.0], plane: Plane::ground() }).unwrap();
        assert_eq!(s.license, Standing::Trial { days_left: 5 });
        assert!(trial.request(export_to(&path)).is_ok());

        let mut ended = app_first_run_on("2026-11-01", &seller);
        let s = ended.request(Request::AddPanel { a: [0.0, 0.0], b: [100.0, 60.0], plane: Plane::ground() }).unwrap();
        assert_eq!(s.license, Standing::TrialEnded);
        assert_eq!(ended.request(export_to(&path)).unwrap_err(), "The trial has ended. Enter a license to export");
        // Everything else still works: edit, undo, save, open.
        ended.request(Request::EndStroke).unwrap();
        ended.request(Request::Undo).unwrap();
        ended.request(Request::Redo).unwrap();
        let project = temp("after-trial.boxcad");
        assert!(ended.request(Request::Save { path: project.clone() }).is_ok());
        assert_eq!(ended.request(Request::Open { path: project.clone() }).unwrap().design.scene.panels.len(), 1);

        // A license unlocks export at once, and removing it locks it again.
        let key = seller.sell(&["boxcad"], "2027-11-28");
        let s = ended.request(Request::EnterLicense { key }).unwrap();
        assert!(matches!(s.license, Standing::Licensed { .. }));
        assert_eq!(s.design.scene.panels.len(), 1, "entering a license leaves the design alone");
        assert!(ended.request(export_to(&path)).is_ok());
        assert_eq!(ended.request(Request::RemoveLicense).unwrap().license, Standing::TrialEnded);
        assert!(ended.request(export_to(&path)).is_err());

        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(&project).unwrap();
    }

    #[test]
    fn the_app_passes_on_what_a_move_snapped_to() {
        let seller = crate::license::testing::Seller::new();
        let mut app = app_first_run_on("2026-12-01", &seller);
        app.request(Request::AddPanel { a: [0.0, 0.0], b: [100.0, 60.0], plane: Plane::ground() }).unwrap();
        app.request(Request::EndStroke).unwrap();
        let s = app.request(Request::AddPanel { a: [150.0, 0.0], b: [200.0, 60.0], plane: Plane::ground() }).unwrap();
        app.request(Request::EndStroke).unwrap();
        let id = s.design.scene.panels[1].id;
        let s = app.request(Request::MovePanel { id, by: [-48.0, 0.0, 0.0], snap: Some(3.0), in_drag: false }).unwrap();
        assert_eq!(s.design.snaps.len(), 2, "against the first panel, and level with it");
        assert_eq!(s.design.scene.panels[1].outline[0], [150.0, 0.0]);
        assert_eq!(s.design.scene.panels[1].origin, [-50.0, 0.0, 0.0]);
        assert!(app.snapshot().design.snaps.is_empty());
    }

    #[test]
    fn a_bad_license_key_is_refused_in_plain_words() {
        let seller = crate::license::testing::Seller::new();
        let mut app = app_first_run_on("2026-12-01", &seller);
        let enter = |key: &str| serde_json::from_str::<Request>(&format!(r#"{{"command":"enter_license","args":{{"key":"{key}"}}}}"#)).unwrap();
        assert_eq!(app.request(enter("hello")).unwrap_err(), "That is not a Box CAD license key");
        let forged = crate::license::testing::Seller::new().sell(&["boxcad"], "2099-01-01");
        assert_eq!(app.request(enter(&forged)).unwrap_err(), "That license key is not valid. Check that all of it was copied");
        assert_eq!(app.snapshot().license, Standing::Trial { days_left: 5 });
    }

    #[test]
    fn the_snapshot_carries_the_design_and_the_license_side_by_side() {
        let seller = crate::license::testing::Seller::new();
        let app = app_first_run_on("2026-12-01", &seller);
        let json = serde_json::to_value(app.snapshot()).unwrap();
        assert_eq!(json["name"], "Untitled");
        assert_eq!(json["license"], serde_json::json!({ "state": "trial", "days_left": 5 }));
        let mut licensed = app_first_run_on("2026-12-01", &seller);
        let s = licensed.request(Request::EnterLicense { key: seller.sell(&["boxcad"], "2027-11-28") }).unwrap();
        assert_eq!(
            serde_json::to_value(s).unwrap()["license"],
            serde_json::json!({ "state": "licensed", "name": "Ada Maker", "updates_until": "2027-11-28" })
        );
    }
}
