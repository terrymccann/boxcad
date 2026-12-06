//! What the app asks of an open design: a snapshot of everything the interface
//! shows, and the changes its controls make. Each change is one labelled edit,
//! so it can be undone. The shell passes these straight through.

use crate::boxes::{BoxError, BoxShape, FloorFit, Polygon, PolygonSize};
use crate::edit::{Edit, EditError, Item, ItemId};
use crate::export::Format;
use crate::flat::{Flat, flat_of};
use crate::history::History;
use crate::id::{EntityId, JointId, MaterialId, PanelId, SketchId};
use crate::library::{LibraryEntry, MaterialLibrary};
use crate::machine::Machine;
use crate::license::{Date, LicenseStore, Standing};
use crate::attach::{attachment_of, floor_for_wall, floor_redrawn, outward, room_between, side_of_attachment, span_of};
use crate::id::AttachmentId;
use crate::model::{
    Along, Attachment, DisplayUnits, Document, Fit, Grain, Joint, Span, JointEnd, JointKind, Material, Panel, Plane, SheetSize, Sketch,
    ThicknessSide,
};
use crate::rect::{Rect, Side, rect_of, reshaped, side_of};
use crate::scene::{Scene, scene_of};
use crate::snap::{Alignment, Snap, snap_move};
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
    /// A part is too big for its sheet. Export stops; nothing is cut down to fit.
    #[error("{0}")]
    Oversized(String),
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
    #[error("A panel needs a name")]
    NoName,
    #[error("Another panel is already called {0}")]
    NameTaken(String),
    #[error("That material is no longer in the design")]
    NoSuchMaterial,
    #[error("A material needs a name")]
    MaterialNeedsName,
    #[error("Another material is already called {0}")]
    MaterialNameTaken(String),
    #[error("{0} is still used by {1}. Give {2} another material first")]
    MaterialInUse(String, String, &'static str),
    #[error("A design needs at least one material")]
    LastMaterial,
    #[error("The {0} row has no slot {1}. Count from 1 at the end with the cut-off corner, up to {2}")]
    NoSuchSlot(&'static str, u32, u32),
    #[error("Press an upright panel to stand a divider against it")]
    NotAWall,
    #[error("There is no panel facing that one for a divider to reach")]
    NothingOpposite,
    #[error("That panel is not a divider held between two others")]
    NotADivider,
    #[error("That would put the divider outside the space it divides")]
    DividerOutside,
    #[error("Walls can only be raised on a panel lying flat")]
    NotAFloor,
    #[error("A wall can only stand on a straight edge")]
    NotAStraightEdge,
    #[error("That floor is not a polygon with equal sides and one side along the front, so it cannot be resized this way")]
    NotAPolygonBox,
    #[error("{0} stands on a floor that is not a rectangle, so it cannot be pulled in or out or made longer. Its top edge can still be pulled to change its height")]
    FollowsItsFloor(String),
    #[error("{0} is turned to the others, and a divider can only stand against a wall that is squared up")]
    TurnedWall(String),
    #[error("That floor already has a wall on every edge chosen")]
    AlreadyWalled,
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
        /// How tightly it goes together. Left out, each joint keeps its own.
        #[serde(default)]
        fit: Option<Fit>,
    },
    /// Make the same choice for several joints at once, each named by its two panels.
    SetJoints {
        joints: Vec<[PanelId; 2]>,
        kind: JointKind,
        #[serde(default)]
        finger_width: Option<f64>,
        #[serde(default)]
        finger_count: Option<u32>,
        /// How tightly it goes together. Left out, each joint keeps its own.
        #[serde(default)]
        fit: Option<Fit>,
    },
    /// Choose how tightly several joints go together, each named by its two
    /// panels, leaving everything else about them as it is.
    SetJointsFit { joints: Vec<[PanelId; 2]>, fit: Fit },
    /// The room a material gives a press, a snug and a loose joint, in millimeters.
    SetMaterialFits { id: MaterialId, press: f64, snug: f64, loose: f64 },
    /// Write a material's fit test strip, to cut and try.
    ExportFitTest { id: MaterialId, path: PathBuf, format: Format },
    /// Set a material's kerf and fits from its cut fit test: the first slot
    /// of each row that the key's tab goes into, counting from 1 at the end
    /// with the cut-off corner. A row left out is left as it is.
    ApplyFitTest {
        id: MaterialId,
        #[serde(default)]
        kerf_slot: Option<u32>,
        #[serde(default)]
        thickness_slot: Option<u32>,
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
    /// Start drawing a polygon box: a floor of `sides` equal sides about
    /// `center` on the ground, one side along the front, with a wall standing
    /// on every edge. `size` is any one of its outside sizes, and `height` is
    /// the box height. This begins a drag.
    AddPolygonBox { center: [f64; 2], sides: u32, size: PolygonSize, height: f64 },
    /// Move or resize a polygon box by its floor, and give its walls a new
    /// box height. Whatever is left out stays as it is. The number of sides
    /// cannot be changed.
    SetPolygonBox {
        floor: PanelId,
        #[serde(default)]
        center: Option<[f64; 2]>,
        #[serde(default)]
        size: Option<PolygonSize>,
        #[serde(default)]
        height: Option<f64>,
        #[serde(default)]
        in_drag: bool,
    },
    /// Start drawing a floor: a rectangular panel lying on the ground.
    AddFloor { a: [f64; 2], b: [f64; 2] },
    /// Raise walls on edges of a floor. `height` is the box height: from the
    /// floor's underside to the top of the walls. Edges that already have a
    /// wall are passed over. This begins a drag.
    AddWalls { floor: PanelId, edges: Vec<EntityId>, height: f64 },
    /// Give walls that stand on a floor a new box height.
    SetWallsHeight { panels: Vec<PanelId>, height: f64, in_drag: bool },
    /// Stand a divider against an upright panel, reaching across to the panel
    /// that faces it. `point` is where on the first panel it was pressed: the
    /// divider starts there, on that side. This begins a drag.
    /// With `far` it reaches to the farthest panel facing the first, crossing any between.
    AddDivider {
        from: PanelId,
        point: [f64; 3],
        #[serde(default)]
        far: bool,
    },
    /// Slide a divider along the panels it runs between, so that its middle is
    /// at `at` on the world axis it faces along. With `snap`, a reach in
    /// millimeters, it settles on the middle or an even share if one is within reach.
    SetDividerAt {
        id: PanelId,
        at: f64,
        #[serde(default)]
        snap: Option<f64>,
        in_drag: bool,
    },
    /// Put a divider's nearer face `distance` from the start of its space,
    /// and choose whether it keeps that distance or its share of the space
    /// when the space changes size.
    SetDividerPlace { id: PanelId, distance: f64, keep_share: bool },
    SetPanelRect { id: PanelId, a: [f64; 2], b: [f64; 2], in_drag: bool },
    SetPanelSize { id: PanelId, width: f64, length: f64 },
    MovePanelEdge { id: PanelId, edge: EntityId, to: [f64; 2], in_drag: bool },
    DeletePanel { id: PanelId },
    /// Add a material to the design: a copy of `like`, or of the material
    /// being drawn in. New panels are then drawn in it.
    AddMaterial {
        #[serde(default)]
        like: Option<MaterialId>,
    },
    RenameMaterial { id: MaterialId, name: String },
    /// Take a material out of the design. Refused while a panel is cut from it.
    DeleteMaterial { id: MaterialId },
    /// Draw new panels in this material. Not an undo step.
    UseMaterial { id: MaterialId },
    /// Cut these panels from another of the design's materials.
    SetPanelsMaterial { ids: Vec<PanelId>, material: MaterialId },
    /// Keep a copy of one of the design's materials in the library on this
    /// machine, in place of any entry of the same name.
    SaveMaterialToLibrary { id: MaterialId },
    /// Copy a library entry into the design. New panels are then drawn in it.
    AddMaterialFromLibrary { name: String },
    RemoveMaterialFromLibrary { name: String },
    /// The area this machine's laser can cut, in millimeters. Parts are laid
    /// out on the smaller of this and each material's sheet. It is saved on
    /// this machine, not in the project, and is not an undo step.
    SetBed { width: f64, length: f64 },
    /// The laser's bed sets no limit: parts are laid out on whole sheets.
    ClearBed,
    /// Remove several panels as one undo step.
    DeletePanels { ids: Vec<PanelId> },
    RenamePanel { id: PanelId, name: String },
    /// Move several panels by the same distance. The first is the one being
    /// dragged: with `snap` it is the one that lines up with things. Panels
    /// that hold on to a floor or to walls follow those instead.
    MovePanels {
        ids: Vec<PanelId>,
        by: [f64; 3],
        #[serde(default)]
        snap: Option<f64>,
        in_drag: bool,
    },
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
    library: MaterialLibrary,
    machine: Machine,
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
    /// The materials kept on this machine, for any design to copy.
    pub library: Vec<LibraryEntry>,
    /// The area this machine's laser can cut, if the user has said.
    pub bed: Option<SheetSize>,
}

impl App {
    /// Start the app as a user runs it: an empty design, and the license
    /// record from the app's data folder.
    pub fn start() -> Self {
        let folder = crate::license::data_folder();
        let license = LicenseStore::open(folder.as_deref(), crate::license::PUBLIC_KEYS, Date::today());
        let mut app = App::with(license, Date::today, crate::license::release_date());
        app.library = MaterialLibrary::open(folder.as_deref());
        app.with_machine(Machine::open(folder.as_deref()))
    }

    /// Start with a given license record, clock and release date, and a
    /// materials library that is not saved anywhere.
    pub fn with(license: LicenseStore, today: fn() -> Date, released: Date) -> Self {
        App { design: new_design(), license, library: MaterialLibrary::in_memory(), machine: Machine::in_memory(), today, released }
    }

    /// Use this materials library in place of the one the app started with.
    pub fn with_library(mut self, library: MaterialLibrary) -> Self {
        self.library = library;
        self
    }

    /// Use these machine settings in place of the ones the app started with.
    pub fn with_machine(mut self, machine: Machine) -> Self {
        self.design.set_bed(machine.bed());
        self.machine = machine;
        self
    }

    pub fn snapshot(&self) -> AppSnapshot {
        self.around(self.design.snapshot())
    }

    /// A design's snapshot with what the app itself knows.
    fn around(&self, design: Snapshot) -> AppSnapshot {
        AppSnapshot { design, license: self.standing(), library: self.library.entries().to_vec(), bed: self.machine.bed() }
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
            Request::SaveMaterialToLibrary { id } => {
                let material = self.design.document().material(id).ok_or_else(|| SessionError::NoSuchMaterial.to_string())?;
                self.library.keep(LibraryEntry::of(material))?;
            }
            Request::AddMaterialFromLibrary { name } => {
                let entry = self.library.entry(&name).ok_or_else(|| format!("The library has no material called {name}"))?.clone();
                self.design.add_material(&entry).map_err(|problem| problem.to_string())?;
            }
            Request::RemoveMaterialFromLibrary { name } => self.library.remove(&name)?,
            Request::SetBed { width, length } => {
                self.machine.set_bed(Some(SheetSize { width, length }))?;
                self.design.set_bed(self.machine.bed());
            }
            Request::ClearBed => {
                self.machine.set_bed(None)?;
                self.design.set_bed(None);
            }
            Request::Export { .. } | Request::ExportFitTest { .. } if !self.standing().may_export() => {
                return Err("The trial has ended. Enter a license to export".to_owned());
            }
            design_request => {
                // The design's own answer may carry what a move snapped to.
                let answer = self.design.request(design_request);
                // A design just opened or started anew is laid out for this machine too.
                if self.design.bed() != self.machine.bed() {
                    self.design.set_bed(self.machine.bed());
                    return answer.map(|_| self.snapshot());
                }
                let design = answer?;
                return Ok(self.around(design));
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
        press_clearance: -0.05,
        loose_clearance: 0.05,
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
    /// The material new panels are drawn in.
    pub drawing_material: Option<MaterialId>,
    pub scene: Scene,
    /// The fit test strip of the material being drawn in, to picture it.
    pub fit_strip: Option<crate::fit_test::Strip>,
    /// Why export would stop, if a part is too big for its sheet: what to
    /// tell the user, and what they can do about it.
    pub export_stop: Option<String>,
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
            Request::Export { path, format } => crate::export::write(&self.flat(), &path, format)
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
            Request::SetJoint { a, b, kind, finger_width, finger_count, fit } => {
                self.choose_joints("Change joint", &[[a, b]], kind, finger_width, finger_count, fit)
            }
            Request::SetJoints { joints, kind, finger_width, finger_count, fit } => {
                self.choose_joints("Change joints", &joints, kind, finger_width, finger_count, fit)
            }
            Request::SetJointsFit { joints, fit } => self.set_joints_fit(&joints, fit),
            Request::SetMaterialFits { id, press, snug, loose } => self.set_material_fits(id, press, snug, loose),
            Request::ExportFitTest { id, path, format } => self.export_fit_test(id, &path, format),
            Request::ApplyFitTest { id, kerf_slot, thickness_slot } => self.apply_fit_test(id, kerf_slot, thickness_slot),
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
            Request::AddFloor { a, b } => self.add_floor(a, b).map(|_| ()),
            Request::AddPolygonBox { center, sides, size, height } => self.add_polygon_box(center, sides, size, height).map(|_| ()),
            Request::SetPolygonBox { floor, center, size, height, in_drag } => self.set_polygon_box(floor, center, size, height, in_drag),
            Request::AddWalls { floor, edges, height } => self.add_walls(floor, &edges, height).map(|_| ()),
            Request::SetWallsHeight { panels, height, in_drag } => self.set_walls_height(&panels, height, in_drag),
            Request::AddDivider { from, point, far } => self.add_divider_reaching(from, point, far).map(|_| ()),
            Request::SetDividerAt { id, at, snap, in_drag } => self.set_divider_at(id, at, snap, in_drag).map(|found| snaps = found),
            Request::SetDividerPlace { id, distance, keep_share } => self.set_divider_place(id, distance, keep_share),
            Request::SetPanelRect { id, a, b, in_drag } => self.set_panel_rect(id, a, b, in_drag),
            Request::SetPanelSize { id, width, length } => self.set_panel_size(id, width, length),
            Request::MovePanelEdge { id, edge, to, in_drag } => self.move_panel_edge(id, edge, to, in_drag),
            Request::DeletePanel { id } => self.delete_panel(id),
            Request::AddMaterial { like } => self.add_material_like(like).map(|_| ()),
            Request::RenameMaterial { id, name } => self.rename_material(id, &name),
            Request::DeleteMaterial { id } => self.delete_material(id),
            Request::UseMaterial { id } => self.use_material(id),
            Request::SetPanelsMaterial { ids, material } => self.set_panels_material(&ids, material),
            Request::DeletePanels { ids } => self.delete_panels(&ids),
            Request::RenamePanel { id, name } => self.rename_panel(id, &name),
            Request::MovePanels { ids, by, snap, in_drag } => {
                let by = match (snap, ids.first()) {
                    (Some(reach), Some(&first)) if reach.is_finite() && reach > 0.0 => {
                        let (snapped, found) = snap_move(self.document(), first, by, &[0, 1], reach);
                        // Lining up with another panel of the same group means nothing.
                        if found.iter().any(|s| ids.contains(&s.panel)) {
                            by
                        } else {
                            snaps = found;
                            snapped
                        }
                    }
                    _ => by,
                };
                self.move_panels(&ids, by, in_drag)
            }
            // A divider held between two panels can only slide along them.
            Request::MovePanel { id, by, snap, in_drag } if span_of(self.document(), id).is_some() => {
                self.slide_divider(id, by, snap, in_drag).map(|found| snaps = found)
            }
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
            Request::EnterLicense { .. }
            | Request::RemoveLicense
            | Request::SaveMaterialToLibrary { .. }
            | Request::AddMaterialFromLibrary { .. }
            | Request::RemoveMaterialFromLibrary { .. }
            | Request::SetBed { .. }
            | Request::ClearBed => Err(SessionError::NotADesignRequest),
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
        let flat = flat_of(document, &built, self.bed());
        Snapshot {
            name: file_name.unwrap_or_else(|| document.name.clone()),
            file: self.file().map(|f| f.to_string_lossy().into_owned()),
            modified: self.is_modified(),
            undo: self.next_undo().map(str::to_owned),
            redo: self.next_redo().map(str::to_owned),
            display_units: document.display_units,
            materials: document.materials.clone(),
            drawing_material: self.drawing_material().map(|m| m.id),
            scene: scene_of(document, &built),
            fit_strip: self.drawing_material().map(|m| crate::fit_test::strip(m.thickness)),
            export_stop: crate::export::oversized(&flat),
            flat,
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
        // A new thickness moves every wall that stands on a floor of this material.
        self.commit(label, None, Edit::Replace(Item::Material(changed)))
    }

    /// Everything to cut, laid out for the laser's bed.
    pub fn flat(&self) -> Flat {
        flat_of(self.document(), &crate::joints::build(self.document()), self.bed())
    }

    /// A name no material in the design has yet: `base` itself, or `base`
    /// with the lowest free number after it.
    fn fresh_material_name(&self, base: &str) -> String {
        let taken = |name: &str| self.document().materials.iter().any(|m| m.name == name);
        if !taken(base) {
            return base.to_owned();
        }
        // "Birch ply 2" is copied as "Birch ply 3", not "Birch ply 2 2".
        let stem = match base.rsplit_once(' ') {
            Some((stem, number)) if !stem.is_empty() && number.parse::<u32>().is_ok() => stem,
            _ => base,
        };
        (2..).map(|n| format!("{stem} {n}")).find(|name| !taken(name)).expect("some number is free")
    }

    /// Add a material with these numbers to the design, under a name no other
    /// material has, and draw new panels in it.
    pub fn add_material(&mut self, entry: &LibraryEntry) -> Result<MaterialId, SessionError> {
        let material = Material {
            id: MaterialId(self.allocate_id()),
            name: self.fresh_material_name(entry.name.trim()),
            thickness: entry.thickness,
            kerf: entry.kerf,
            sheet: entry.sheet,
            grain: entry.grain,
            joint_clearance: entry.joint_clearance,
            press_clearance: entry.press_clearance,
            loose_clearance: entry.loose_clearance,
        };
        let id = material.id;
        self.apply("Add material", Edit::add(Item::Material(material)))?;
        self.draw_in(id);
        Ok(id)
    }

    /// Add a copy of one of the design's materials, or of the one being drawn in.
    pub fn add_material_like(&mut self, like: Option<MaterialId>) -> Result<MaterialId, SessionError> {
        let like = match like {
            Some(id) => self.document().material(id).ok_or(SessionError::NoSuchMaterial)?,
            None => self.drawing_material().ok_or(SessionError::NoMaterial)?,
        };
        self.add_material(&LibraryEntry::of(like))
    }

    pub fn rename_material(&mut self, id: MaterialId, name: &str) -> Result<(), SessionError> {
        let material = self.document().material(id).ok_or(SessionError::NoSuchMaterial)?;
        let name = name.trim();
        if name.is_empty() {
            return Err(SessionError::MaterialNeedsName);
        }
        if material.name == name {
            return Ok(());
        }
        // Sheets of parts are told apart by their material's name.
        if self.document().materials.iter().any(|other| other.id != id && other.name == name) {
            return Err(SessionError::MaterialNameTaken(name.to_owned()));
        }
        let renamed = Material { name: name.to_owned(), ..material.clone() };
        Ok(self.apply("Rename material", Edit::Replace(Item::Material(renamed)))?)
    }

    /// Take a material out of the design, unless a panel is cut from it or it
    /// is the only one.
    pub fn delete_material(&mut self, id: MaterialId) -> Result<(), SessionError> {
        let document = self.document();
        let material = document.material(id).ok_or(SessionError::NoSuchMaterial)?;
        let users: Vec<&str> = document.panels.iter().filter(|p| p.material == id).map(|p| p.name.as_str()).collect();
        match users[..] {
            [] => {}
            [only] => return Err(SessionError::MaterialInUse(material.name.clone(), only.to_owned(), "it")),
            [first, ..] => {
                let who = format!("{first} and {} more", users.len() - 1);
                return Err(SessionError::MaterialInUse(material.name.clone(), who, "them"));
            }
        }
        if document.materials.len() == 1 {
            return Err(SessionError::LastMaterial);
        }
        Ok(self.apply("Delete material", Edit::Remove(ItemId::Material(id)))?)
    }

    /// Draw new panels in this material.
    pub fn use_material(&mut self, id: MaterialId) -> Result<(), SessionError> {
        self.document().material(id).ok_or(SessionError::NoSuchMaterial)?;
        self.draw_in(id);
        Ok(())
    }

    /// Cut these panels from another of the design's materials, as one undo
    /// step. Each thickens from the face it was drawn on; walls that stand on
    /// a floor, and dividers, then settle against what holds them.
    pub fn set_panels_material(&mut self, ids: &[PanelId], material: MaterialId) -> Result<(), SessionError> {
        let document = self.document();
        document.material(material).ok_or(SessionError::NoSuchMaterial)?;
        let mut changed: Vec<PanelId> = Vec::new();
        let mut edits = Vec::new();
        for &id in ids {
            let panel = document.panel(id).ok_or(SessionError::NoSuchPanel)?;
            if panel.material != material && !changed.contains(&id) {
                changed.push(id);
                edits.push(Edit::Replace(Item::Panel(Panel { material, ..panel.clone() })));
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
        Ok(self.commit("Change material", None, Edit::Group(edits))?)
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
        let number = 1 + self
            .document()
            .panels
            .iter()
            .filter_map(|p| p.name.strip_prefix("Panel ")?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        self.add_named(format!("Panel {number}"), plane, a, b)
    }

    /// Start drawing a floor: a rectangular panel lying on the ground, named
    /// as one. Like [`History::add_panel`], this begins a drag.
    pub fn add_floor(&mut self, a: [f64; 2], b: [f64; 2]) -> Result<PanelId, SessionError> {
        let name = self.fresh_name("Floor");
        self.add_named(name, Plane::ground(), a, b)
    }

    /// `base` if no panel has that name yet, or `base` with the next free number.
    fn fresh_name(&self, base: &str) -> String {
        let taken = self.document().panels.iter().filter_map(|p| match p.name.strip_prefix(base)? {
            "" => Some(1),
            rest => rest.strip_prefix(' ')?.parse::<u32>().ok(),
        });
        match taken.max() {
            None => base.to_owned(),
            Some(highest) => format!("{base} {}", highest + 1),
        }
    }

    fn add_named(&mut self, name: String, plane: Plane, a: [f64; 2], b: [f64; 2]) -> Result<PanelId, SessionError> {
        let rect = checked(Rect::spanning(a, b))?;
        if !plane.is_sound() {
            return Err(SessionError::BadPlane);
        }
        let material = self.drawing_material().ok_or(SessionError::NoMaterial)?.id;

        let sketch_id = SketchId(self.allocate_id());
        let sides = std::array::from_fn(|_| EntityId(self.allocate_id()));
        let outline = Sketch::rectangle(
            sketch_id,
            format!("{name} outline"),
            plane,
            rect.min,
            rect.width(),
            rect.length(),
            sides,
        );
        let panel = Panel {
            id: PanelId(self.allocate_id()),
            name,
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

    /// Start drawing an open box of the material being drawn in: a floor and four
    /// walls as five ordinary panels, butt-jointed. Returns them in the order
    /// floor, front wall, back wall, left wall, right wall. This begins a drag:
    /// [`History::set_box`] with `in_drag` set folds into the same undo step.
    pub fn add_box(&mut self, shape: BoxShape) -> Result<[PanelId; 5], SessionError> {
        let material = self.drawing_material().ok_or(SessionError::NoMaterial)?;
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

        let mut edits = Vec::with_capacity(14);
        let mut floor_edges = [EntityId(0); 4];
        let mut ids = [PanelId(0); 5];
        let mut key = None;
        for (i, part) in parts.iter().enumerate() {
            let name = if number == 1 { part.name.to_owned() } else { format!("{} {number}", part.name) };
            let sketch_id = SketchId(self.allocate_id());
            let sides: [EntityId; 4] = std::array::from_fn(|_| EntityId(self.allocate_id()));
            if i == 0 {
                // The floor's edges, drawn front, right, back, left.
                floor_edges = sides;
            }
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
        // Walls that stand on the floor hold on to it: front, back, left, right.
        if shape.floor == FloorFit::Under {
            for (wall, edge) in [(1, floor_edges[0]), (2, floor_edges[2]), (3, floor_edges[3]), (4, floor_edges[1])] {
                let id = AttachmentId(self.allocate_id());
                edits.push(Edit::add(Item::Attachment(Attachment { id, panel: ids[wall], to: ids[0], edge })));
            }
        }
        self.apply_opening_stroke("Draw box", Edit::Group(edits), key.expect("a box has a floor"))?;
        Ok(ids)
    }

    /// Raise walls on edges of a floor, each standing on the floor along its
    /// edge and holding on to it. `height` is the box height, from the floor's
    /// underside to the top of the walls. Edges that already have a wall are
    /// passed over. Returns the new walls. This begins a drag:
    /// [`History::set_walls_height`] with `in_drag` set is the same undo step.
    pub fn add_walls(&mut self, floor: PanelId, edges: &[EntityId], height: f64) -> Result<Vec<PanelId>, SessionError> {
        let document = self.document();
        let base = document.panel(floor).ok_or(SessionError::NoSuchPanel)?;
        let depth = crate::attach::floor_depth(document, floor).ok_or(SessionError::NotAFloor)?;
        let outline = document.sketch(base.sketch).ok_or(SessionError::NoSuchPanel)?;
        let material = base.material;
        let rise = height - depth;
        if !(rise.is_finite() && rise > 0.0) {
            return Err(BoxError::TooLow.into());
        }
        let mut free = Vec::new();
        for &edge in edges {
            // On a rectangular floor a wall is named for its side.
            let side = side_of(outline, edge);
            if side.is_none() {
                match outline.entities.iter().find(|e| e.id == edge).map(|e| &e.shape) {
                    Some(crate::model::Shape::Line { .. }) if crate::attach::has_edge(document, floor, edge) => {}
                    Some(_) => return Err(SessionError::NotAStraightEdge),
                    None => return Err(SessionError::NoSuchEdge),
                }
            }
            let walled = document.attachments.iter().any(|a| a.to == floor && a.edge == edge);
            if !walled && !free.iter().any(|(e, _)| *e == edge) {
                free.push((edge, side));
            }
        }
        if free.is_empty() {
            return Err(SessionError::AlreadyWalled);
        }

        let (edits, walls, key) = self.walls_on(floor, material, free, rise);
        self.end_stroke();
        self.commit("Raise walls", key, Edit::Group(edits))?;
        Ok(walls)
    }

    /// The edits that add a wall `rise` high on each of these edges of a
    /// floor, each holding on to it, with the new walls and the sketch of the
    /// first. A wall on a rectangular floor is named for its side.
    fn walls_on(&mut self, floor: PanelId, material: MaterialId, edges: Vec<(EntityId, Option<Side>)>, rise: f64) -> (Vec<Edit>, Vec<PanelId>, Option<ItemId>) {
        let mut edits = Vec::new();
        let mut walls = Vec::new();
        let mut key = None;
        // Walls with no side to be named for are numbered, on from the highest "Wall" there is.
        let mut numbered = self.document().panels.iter().filter_map(|p| p.name.strip_prefix("Wall ")?.parse::<u32>().ok()).max().unwrap_or(0);
        for (edge, side) in edges {
            let name = match side {
                Some(Side::MinY) => self.fresh_name("Front wall"),
                Some(Side::MaxY) => self.fresh_name("Back wall"),
                Some(Side::MinX) => self.fresh_name("Left wall"),
                Some(Side::MaxX) => self.fresh_name("Right wall"),
                None => {
                    numbered += 1;
                    format!("Wall {numbered}")
                }
            };
            let sketch_id = SketchId(self.allocate_id());
            let sides = std::array::from_fn(|_| EntityId(self.allocate_id()));
            // Drawn anywhere at the right height; its attachment then puts it in place.
            let drawn = Sketch::rectangle(sketch_id, format!("{name} outline"), Plane::facing_front(0.0), [0.0, 0.0], 1.0, rise, sides);
            let wall = Panel { id: PanelId(self.allocate_id()), name, sketch: sketch_id, material, thickness_side: ThicknessSide::Positive };
            let held = Attachment { id: AttachmentId(self.allocate_id()), panel: wall.id, to: floor, edge };
            walls.push(wall.id);
            key.get_or_insert(ItemId::Sketch(sketch_id));
            edits.extend([Edit::add(Item::Sketch(drawn)), Edit::add(Item::Panel(wall)), Edit::add(Item::Attachment(held))]);
        }
        (edits, walls, key)
    }

    /// Start drawing a polygon box of the material being drawn in: a floor of
    /// equal sides, one of them along the front, and a wall standing on every
    /// edge and holding on to it. Returns the floor, then the walls going
    /// counter-clockwise from the front. This begins a drag:
    /// [`History::set_polygon_box`] with `in_drag` set is the same undo step.
    pub fn add_polygon_box(&mut self, center: [f64; 2], sides: u32, size: PolygonSize, height: f64) -> Result<Vec<PanelId>, SessionError> {
        let material = self.drawing_material().ok_or(SessionError::NoMaterial)?;
        let (material, thickness) = (material.id, material.thickness);
        let polygon = Polygon::sized(sides, center, size)?;
        let rise = height - thickness;
        if !(rise.is_finite() && rise > 0.0) {
            return Err(BoxError::TooLow.into());
        }
        let name = self.fresh_name("Floor");
        let sketch_id = SketchId(self.allocate_id());
        let corners = polygon.corners();
        let entities: Vec<crate::model::Entity> = (0..corners.len())
            .map(|k| crate::model::Entity { id: EntityId(self.allocate_id()), shape: crate::model::Shape::Line { from: corners[k], to: corners[(k + 1) % corners.len()] } })
            .collect();
        let edges = entities.iter().map(|e| (e.id, None)).collect();
        let outline = Sketch { id: sketch_id, name: format!("{name} outline"), plane: Plane::ground(), entities };
        let floor = Panel { id: PanelId(self.allocate_id()), name, sketch: sketch_id, material, thickness_side: ThicknessSide::Positive };
        let floor_id = floor.id;
        let mut edits = vec![Edit::add(Item::Sketch(outline)), Edit::add(Item::Panel(floor))];
        let (walls, ids, _) = self.walls_on(floor_id, material, edges, rise);
        edits.extend(walls);
        self.end_stroke();
        self.commit("Draw polygon box", Some(ItemId::Sketch(sketch_id)), Edit::Group(edits))?;
        Ok(std::iter::once(floor_id).chain(ids).collect())
    }

    /// Move or resize a polygon box by its floor, and give the walls that
    /// stand on it a new box height. Whatever is `None` stays as it is. The
    /// floor keeps its edges' ids, and its walls follow it. With `in_drag`
    /// set this is one moment of a drag.
    pub fn set_polygon_box(&mut self, floor: PanelId, center: Option<[f64; 2]>, size: Option<PolygonSize>, height: Option<f64>, in_drag: bool) -> Result<(), SessionError> {
        let document = self.document();
        let panel = document.panel(floor).ok_or(SessionError::NoSuchPanel)?;
        let sketch = document.sketch(panel.sketch).ok_or(SessionError::NoSuchPanel)?;
        let now = Polygon::of(sketch).ok_or(SessionError::NotAPolygonBox)?;
        let wanted = Polygon::sized(now.sides, center.unwrap_or(now.center), size.unwrap_or(PolygonSize::Radius(now.radius)))?;
        let key = ItemId::Sketch(sketch.id);
        let mut edits = Vec::new();
        if wanted != now {
            // Redrawn in the floor's own x and y, each line keeping its id.
            let at = sketch.plane.origin;
            let corners: Vec<[f64; 2]> = wanted.corners().iter().map(|c| [c[0] - at[0], c[1] - at[1]]).collect();
            let mut redrawn = sketch.clone();
            for (k, entity) in redrawn.entities.iter_mut().enumerate() {
                entity.shape = crate::model::Shape::Line { from: corners[k], to: corners[(k + 1) % corners.len()] };
            }
            edits.push(Edit::Replace(Item::Sketch(redrawn)));
        }
        if let Some(height) = height {
            let rise = height - crate::attach::floor_depth(document, floor).ok_or(SessionError::NotAFloor)?;
            if !(rise.is_finite() && rise > 0.0) {
                return Err(BoxError::TooLow.into());
            }
            for attachment in document.attachments.iter().filter(|a| a.to == floor) {
                let Some(wall) = document.panel(attachment.panel).and_then(|wall| document.sketch(wall.sketch)) else { continue };
                let Some(rect) = rect_of(wall) else { continue };
                if rect.length() != rise {
                    let taller = Rect { min: rect.min, max: [rect.max[0], rect.min[1] + rise] };
                    edits.push(Edit::Replace(Item::Sketch(reshaped(wall, taller).ok_or(SessionError::NotRectangular)?)));
                }
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
        Ok(self.commit("Resize polygon box", in_drag.then_some(key), Edit::Group(edits))?)
    }

    /// Give walls that stand on a floor a new box height: from the floor's
    /// underside to the top of each wall.
    pub fn set_walls_height(&mut self, walls: &[PanelId], height: f64, in_drag: bool) -> Result<(), SessionError> {
        let document = self.document();
        let mut edits = Vec::new();
        let mut key = None;
        for &id in walls {
            let wall = document.panel(id).ok_or(SessionError::NoSuchPanel)?;
            let sketch = document.sketch(wall.sketch).ok_or(SessionError::NoSuchPanel)?;
            let attachment = attachment_of(document, id).ok_or(SessionError::NotAFloor)?;
            let depth = crate::attach::floor_depth(document, attachment.to).ok_or(SessionError::NotAFloor)?;
            let rise = height - depth;
            if !(rise.is_finite() && rise > 0.0) {
                return Err(BoxError::TooLow.into());
            }
            let now = rect_of(sketch).ok_or(SessionError::NotRectangular)?;
            key.get_or_insert(ItemId::Sketch(sketch.id));
            if now.length() != rise {
                let taller = Rect { min: now.min, max: [now.max[0], now.min[1] + rise] };
                edits.push(Edit::Replace(Item::Sketch(reshaped(sketch, taller).ok_or(SessionError::NotRectangular)?)));
            }
        }
        let Some(key) = key else { return Ok(()) };
        if edits.is_empty() {
            return Ok(());
        }
        Ok(self.commit("Change wall height", in_drag.then_some(key), Edit::Group(edits))?)
    }

    /// Stand a divider against an upright panel, reaching across to the
    /// nearest panel that faces it. `point` is where the first panel was
    /// pressed: the divider starts there, on the side that was pressed if
    /// there is something facing it on that side. It is as high as the lower
    /// of the two panels, and holds on to both. This begins a drag.
    pub fn add_divider(&mut self, from: PanelId, point: [f64; 3]) -> Result<PanelId, SessionError> {
        self.add_divider_reaching(from, point, false)
    }

    /// Stand a divider as [`History::add_divider`] does. With `far` it reaches
    /// to the farthest panel facing the pressed one instead of the nearest, and
    /// crosses whatever stands between, to be joined to each with a half-lap.
    pub fn add_divider_reaching(&mut self, from: PanelId, point: [f64; 3], far: bool) -> Result<PanelId, SessionError> {
        let document = self.document();
        let pressed = document.panel(from).ok_or(SessionError::NoSuchPanel)?;
        // An upright rectangle that is not squared up with the world's axes.
        let plane = document.sketch(pressed.sketch).ok_or(SessionError::NoSuchPanel)?.plane;
        if crate::joints::solid_of(document, from).is_none() && plane.y_axis == [0.0, 0.0, 1.0] && plane.x_axis[2] == 0.0 {
            return Err(SessionError::TurnedWall(pressed.name.clone()));
        }
        let wall = crate::joints::solid_of(document, from).ok_or(SessionError::NotAWall)?;
        if wall.normal == 2 || !point.iter().all(|v| v.is_finite()) {
            return Err(SessionError::NotAWall);
        }
        let (n, across) = (wall.normal, 1 - wall.normal);
        // Panels that face the pressed one, with the pressed point between their ends.
        let facing = document.panels.iter().filter(|p| p.id != from).filter_map(|p| {
            let other = crate::joints::solid_of(document, p.id)?;
            let level = other.lo[2] < wall.hi[2] && other.hi[2] > wall.lo[2];
            let beside = other.lo[across] <= point[across] && point[across] <= other.hi[across];
            (other.normal == n && level && beside).then_some((p.id, other))
        });
        // The one to reach on each side; the pressed face's side is tried first.
        let mut behind: Option<(PanelId, f64)> = None;
        let mut ahead: Option<(PanelId, f64)> = None;
        for (id, other) in facing {
            // Nearer wins, or farther when reaching all the way.
            let better = |gap: f64, best: f64| if far { gap > best } else { gap < best };
            if other.lo[n] >= wall.hi[n] - 1e-6 {
                let gap = other.lo[n] - wall.hi[n];
                if ahead.is_none_or(|(_, g)| better(gap, g)) {
                    ahead = Some((id, gap));
                }
            } else if other.hi[n] <= wall.lo[n] + 1e-6 {
                let gap = wall.lo[n] - other.hi[n];
                if behind.is_none_or(|(_, g)| better(gap, g)) {
                    behind = Some((id, gap));
                }
            }
        }
        let front_pressed = point[n] >= (wall.lo[n] + wall.hi[n]) / 2.0;
        let (first, second) = if front_pressed { (ahead, behind) } else { (behind, ahead) };
        let (opposite, _) = first.or(second).ok_or(SessionError::NothingOpposite)?;

        let material = pressed.material;
        let thickness = document.material(material).ok_or(SessionError::NoMaterial)?.thickness;
        let name = self.fresh_name("Divider");
        let divider = PanelId(self.allocate_id());
        let room = room_between(self.document(), [from, opposite], divider).ok_or(SessionError::NothingOpposite)?;
        let rise = room.top - room.foot;
        if rise <= 0.0 || room.far - room.near <= 0.0 || room.to - room.from < thickness {
            return Err(EditError::from(crate::attach::AttachError::NoRoomForDivider).into());
        }
        let offset = (point[across] - thickness / 2.0 - room.from).clamp(0.0, room.to - room.from - thickness);

        let sketch_id = SketchId(self.allocate_id());
        let sides = std::array::from_fn(|_| EntityId(self.allocate_id()));
        // Drawn anywhere at the right height; its span then puts it in place.
        let drawn = Sketch::rectangle(sketch_id, format!("{name} outline"), Plane::facing_front(0.0), [0.0, 0.0], 1.0, rise, sides);
        let panel = Panel { id: divider, name, sketch: sketch_id, material, thickness_side: ThicknessSide::Positive };
        let span = Span { id: AttachmentId(self.allocate_id()), panel: divider, between: [from, opposite], at: Along::Offset(offset) };
        self.end_stroke();
        let edits = vec![Edit::add(Item::Sketch(drawn)), Edit::add(Item::Panel(panel)), Edit::add(Item::Span(span))];
        self.commit("Add divider", Some(ItemId::Sketch(sketch_id)), Edit::Group(edits))?;
        Ok(divider)
    }

    /// Slide a divider so that its middle is at `at` on the world axis it
    /// faces along. With a `reach`, it settles on the middle of its space or
    /// an even share of it, if one is within reach, and keeps that share from
    /// then on; otherwise it keeps its distance from the start of the space.
    /// Returns what it snapped to.
    pub fn set_divider_at(&mut self, id: PanelId, at: f64, reach: Option<f64>, in_drag: bool) -> Result<Vec<Snap>, SessionError> {
        let document = self.document();
        let span = *span_of(document, id).ok_or(SessionError::NotADivider)?;
        let panel = document.panel(id).ok_or(SessionError::NoSuchPanel)?;
        let thickness = document.material(panel.material).ok_or(SessionError::NoMaterial)?.thickness;
        let room = room_between(document, span.between, id).ok_or(SessionError::NotADivider)?;
        if !at.is_finite() {
            return Err(SessionError::BadMove);
        }
        let width = room.to - room.from;
        let mut snaps = Vec::new();
        let mut place = Along::Offset((at - thickness / 2.0 - room.from).clamp(0.0, (width - thickness).max(0.0)));
        if let Some(reach) = reach.filter(|r| r.is_finite() && *r > 0.0) {
            // Halves, thirds and so on up to sixths; the nearest wins, and the simplest of equals.
            let mut best: Option<(f64, u32, u32)> = None;
            for parts in 2..=6u32 {
                for part in 1..parts {
                    let off = (room.from + width * f64::from(part) / f64::from(parts) - at).abs();
                    if off <= reach && best.is_none_or(|(o, ..)| off < o - 1e-9) {
                        best = Some((off, part, parts));
                    }
                }
            }
            if let Some((_, part, parts)) = best {
                place = Along::Share(f64::from(part) / f64::from(parts));
                snaps.push(if (part, parts) == (1, 2) {
                    // Centered in its space, which has no name of its own.
                    Snap { axis: room.across, alignment: Alignment::Centered, panel: span.between[0], name: String::new() }
                } else {
                    Snap { axis: room.across, alignment: Alignment::Even, panel: span.between[0], name: format!("{part}/{parts}") }
                });
            }
        }
        self.place_divider(span, place, in_drag)?;
        Ok(snaps)
    }

    /// Put a divider's nearer face `distance` from the start of its space,
    /// and choose what it keeps when the space changes size: that distance,
    /// or its share of the way across.
    pub fn set_divider_place(&mut self, id: PanelId, distance: f64, keep_share: bool) -> Result<(), SessionError> {
        let document = self.document();
        let span = *span_of(document, id).ok_or(SessionError::NotADivider)?;
        let panel = document.panel(id).ok_or(SessionError::NoSuchPanel)?;
        let thickness = document.material(panel.material).ok_or(SessionError::NoMaterial)?.thickness;
        let room = room_between(document, span.between, id).ok_or(SessionError::NotADivider)?;
        let width = room.to - room.from;
        if !distance.is_finite() || distance < 0.0 || distance > width - thickness {
            return Err(SessionError::DividerOutside);
        }
        let place = if keep_share { Along::Share((distance + thickness / 2.0) / width) } else { Along::Offset(distance) };
        self.place_divider(span, place, false)
    }

    fn place_divider(&mut self, span: Span, at: Along, in_drag: bool) -> Result<(), SessionError> {
        if span.at == at {
            return Ok(());
        }
        let sketch = self.document().panel(span.panel).ok_or(SessionError::NoSuchPanel)?.sketch;
        let edit = Edit::Replace(Item::Span(Span { at, ..span }));
        Ok(self.commit("Move divider", in_drag.then_some(ItemId::Sketch(sketch)), edit)?)
    }

    /// Move a divider by the part of `by` that runs along the panels it stands between.
    fn slide_divider(&mut self, id: PanelId, by: [f64; 3], reach: Option<f64>, in_drag: bool) -> Result<Vec<Snap>, SessionError> {
        if !by.iter().all(|v| v.is_finite()) {
            return Err(SessionError::BadMove);
        }
        let document = self.document();
        let span = span_of(document, id).ok_or(SessionError::NotADivider)?;
        let room = room_between(document, span.between, id).ok_or(SessionError::NotADivider)?;
        let solid = crate::joints::solid_of(document, id).ok_or(SessionError::NotADivider)?;
        if by[room.across] == 0.0 {
            return Ok(Vec::new());
        }
        let middle = (solid.lo[room.across] + solid.hi[room.across]) / 2.0;
        self.set_divider_at(id, middle + by[room.across], reach, in_drag)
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
        // A floor that sits inside the walls no longer carries them.
        if shape.floor == FloorFit::Inside {
            let held = document.attachments.iter().filter(|a| a.to == panels[0] && panels.contains(&a.panel));
            edits.extend(held.map(|a| Edit::Remove(ItemId::Attachment(a.id))));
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
        let document = self.document();
        let panel = document.panel(id).ok_or(SessionError::NoSuchPanel)?;
        let sketch = document.sketch(panel.sketch).ok_or(SessionError::NoSuchPanel)?;
        let now = rect_of(sketch).ok_or(SessionError::NotRectangular)?;
        let wanted = target(sketch, now)?;
        if wanted == now {
            return Ok(());
        }
        let key = ItemId::Sketch(sketch.id);
        // A divider held between two panels can only change height, at its top edge.
        let wanted = match span_of(document, id) {
            Some(_) => Rect { min: now.min, max: [now.max[0], wanted.max[1].max(now.min[1] + SMALLEST_DRAGGED)] },
            None => wanted,
        };
        if wanted == now {
            return Ok(());
        }
        let edit = match attachment_of(document, id) {
            // A wall on a floor changes through its floor.
            Some(attachment) => match self.through_floor(attachment, sketch, now, wanted, 0.0)? {
                Some(edit) => edit,
                None => return Ok(()),
            },
            None => Edit::Replace(Item::Sketch(reshaped(sketch, wanted).ok_or(SessionError::NotRectangular)?)),
        };
        Ok(self.commit(label, in_drag.then_some(key), edit)?)
    }

    /// A change asked of an attached wall, as an edit to its floor and to the
    /// wall's own height. `None` if it changes nothing.
    ///
    /// Only a rectangular floor can be changed this way. On any other, a wall
    /// can be made taller or shorter at its top edge and nothing else: pulling
    /// one edge of such a floor outward would bend its outline out of shape.
    fn through_floor(&self, attachment: &Attachment, sketch: &Sketch, now: Rect, wanted: Rect, out: f64) -> Result<Option<Edit>, SessionError> {
        let document = self.document();
        if !crate::attach::is_rectangular_floor(document, attachment.to) {
            let only_its_top = out == 0.0 && wanted.min == now.min && wanted.max[0] == now.max[0];
            if !only_its_top {
                let name = document.panel(attachment.panel).map_or_else(String::new, |p| p.name.clone());
                return Err(SessionError::FollowsItsFloor(name));
            }
            let height = (wanted.max[1] - now.min[1]).max(SMALLEST_DRAGGED);
            if height == now.length() {
                return Ok(None);
            }
            let taller = Rect { min: now.min, max: [now.max[0], now.min[1] + height] };
            return Ok(reshaped(sketch, taller).map(|taller| Edit::Replace(Item::Sketch(taller))));
        }
        let Some((floor_rect, height)) = floor_for_wall(document, attachment, wanted, out, SMALLEST_DRAGGED) else { return Ok(None) };
        let mut edits = Vec::new();
        let Some(floor) = floor_redrawn(document, attachment.to, floor_rect) else { return Ok(None) };
        if document.sketch(floor.id) != Some(&floor) {
            edits.push(Edit::Replace(Item::Sketch(floor)));
        }
        if height != now.length() {
            let taller = Rect { min: now.min, max: [now.max[0], now.min[1] + height] };
            let Some(taller) = reshaped(sketch, taller) else { return Ok(None) };
            edits.push(Edit::Replace(Item::Sketch(taller)));
        }
        Ok((!edits.is_empty()).then_some(Edit::Group(edits)))
    }

    /// Make an edit together with whatever attached walls must do to follow
    /// it, as one undo step. With a `stroke`, it is one moment of the drag
    /// that key names.
    fn commit(&mut self, label: &str, stroke: Option<ItemId>, edit: Edit) -> Result<(), EditError> {
        let mut after = self.document().clone();
        after.apply(edit.clone())?;
        // A floor that got thicker or thinner takes it out of its walls, so the box stays as tall.
        let held = crate::attach::hold_height(self.document(), &after)?;
        for change in &held {
            after.apply(change.clone())?;
        }
        let follow = crate::attach::settle(&after)?;
        let edit = if held.is_empty() && follow.is_empty() {
            edit
        } else {
            Edit::Group(std::iter::once(edit).chain(held).chain(follow).collect())
        };
        match stroke {
            Some(key) => self.apply_stroke_edit(label, key, edit),
            None => self.apply(label, edit),
        }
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

    /// The room a material gives a press, a snug and a loose joint, in millimeters.
    pub fn set_material_fits(&mut self, id: MaterialId, press: f64, snug: f64, loose: f64) -> Result<(), SessionError> {
        let current = self.document().material(id).ok_or(SessionError::NoSuchMaterial)?;
        let changed = Material { press_clearance: press, joint_clearance: snug, loose_clearance: loose, ..current.clone() };
        if &changed == current {
            return Ok(());
        }
        Ok(self.apply("Change fit", Edit::Replace(Item::Material(changed)))?)
    }

    /// Write a material's fit test strip and key to a file, cut as drawn.
    pub fn export_fit_test(&self, id: MaterialId, path: &std::path::Path, format: Format) -> Result<(), SessionError> {
        let material = self.document().material(id).ok_or(SessionError::NoSuchMaterial)?;
        let sheet = crate::fit_test::sheet(material);
        let file = path.with_extension(format.extension());
        std::fs::write(&file, crate::export::render(&sheet, format))
            .map_err(|e| file_error("export", &file, crate::file::FileError::Io(e)))
    }

    /// Set a material's kerf and fits from its cut fit test, as one undo
    /// step. Press and loose are set one step either side of the new snug.
    pub fn apply_fit_test(&mut self, id: MaterialId, kerf_slot: Option<u32>, thickness_slot: Option<u32>) -> Result<(), SessionError> {
        use crate::fit_test::{KERF_SLOTS, THICKNESS_SLOTS, kerf_of, snug_of};
        let current = self.document().material(id).ok_or(SessionError::NoSuchMaterial)?;
        let mut changed = current.clone();
        if let Some(slot) = kerf_slot {
            changed.kerf = kerf_of(slot).ok_or(SessionError::NoSuchSlot("kerf", slot, KERF_SLOTS))?;
        }
        if let Some(slot) = thickness_slot {
            // The room a slot gives depends on the kerf: the one just picked, or the one typed.
            let snug = snug_of(slot, changed.kerf).ok_or(SessionError::NoSuchSlot("thickness", slot, THICKNESS_SLOTS))?;
            let (press, loose) = crate::model::fits_around(snug);
            (changed.press_clearance, changed.joint_clearance, changed.loose_clearance) = (press, snug, loose);
        }
        if &changed == current {
            return Ok(());
        }
        Ok(self.commit("Apply fit test", None, Edit::Replace(Item::Material(changed)))?)
    }

    /// Choose how tightly several joints go together, as one undo step. Each
    /// is named by its two panels, in either order, and keeps its kind and
    /// its fingers.
    pub fn set_joints_fit(&mut self, joints: &[[PanelId; 2]], fit: Fit) -> Result<(), SessionError> {
        let built = crate::joints::build(self.document());
        let mut edits = Vec::new();
        for &[a, b] in joints {
            let met = built.joints.iter().find(|j| (j.panels == [a, b]) || (j.panels == [b, a])).ok_or(SessionError::NoSuchJoint)?;
            match self.document().joint_between(a, b).cloned() {
                Some(old) if old.fit != fit => edits.push(Edit::Replace(Item::Joint(Joint { fit, ..old }))),
                Some(_) => {}
                None => {
                    let [a, b] = [0, 1].map(|i| JointEnd { panel: met.panels[i], edge: met.edges[i] });
                    let id = JointId(self.allocate_id());
                    edits.push(Edit::add(Item::Joint(Joint { id, a, b, kind: JointKind::Finger, finger_width: None, finger_count: None, fit })));
                }
            }
        }
        match edits.len() {
            0 => Ok(()),
            _ => Ok(self.apply(if joints.len() == 1 { "Change fit" } else { "Change fits" }, Edit::Group(edits))?),
        }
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
        self.choose_joints("Change joint", &[[a, b]], kind, finger_width, finger_count, None)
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
        self.choose_joints("Change joints", joints, kind, finger_width, finger_count, None)
    }

    fn choose_joints(
        &mut self,
        label: &str,
        joints: &[[PanelId; 2]],
        kind: JointKind,
        finger_width: Option<f64>,
        finger_count: Option<u32>,
        fit: Option<Fit>,
    ) -> Result<(), SessionError> {
        let built = crate::joints::build(self.document());
        let mut edits = Vec::new();
        for &[a, b] in joints {
            let met = built
                .joints
                .iter()
                .find(|j| (j.panels == [a, b]) || (j.panels == [b, a]))
                .ok_or(SessionError::NoSuchJoint)?;
            let mut ends = [0, 1].map(|i| JointEnd { panel: met.panels[i], edge: met.edges[i] });
            // Where panels cross, the order asked for is the choice: the first is slotted from above.
            if met.meeting == crate::joints::Meeting::Cross && met.panels != [a, b] {
                ends.swap(0, 1);
            }
            match self.document().joint_between(a, b).cloned() {
                Some(old) => {
                    let new = Joint { id: old.id, a: ends[0], b: ends[1], kind, finger_width, finger_count, fit: fit.unwrap_or(old.fit) };
                    if new != old {
                        edits.push(Edit::Replace(Item::Joint(new)));
                    }
                }
                None => {
                    let id = JointId(self.allocate_id());
                    let fit = fit.unwrap_or_default();
                    edits.push(Edit::add(Item::Joint(Joint { id, a: ends[0], b: ends[1], kind, finger_width, finger_count, fit })));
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
        if span_of(self.document(), id).is_some() {
            return self.slide_divider(id, by, None, in_drag).map(|_| ());
        }
        let key = ItemId::Sketch(sketch.id);
        let edit = match attachment_of(self.document(), id) {
            // A wall on a floor can only go in or out, and takes the floor's edge with it.
            Some(attachment) => {
                let Some(side) = side_of_attachment(self.document(), attachment) else {
                    return Err(SessionError::FollowsItsFloor(panel.name.clone()));
                };
                let (axis, direction) = outward(side);
                let now = rect_of(sketch).ok_or(SessionError::NotRectangular)?;
                match self.through_floor(attachment, sketch, now, now, by[axis] * direction)? {
                    Some(edit) => edit,
                    None => return Ok(()),
                }
            }
            None => {
                let mut moved = sketch.clone();
                for (at, distance) in moved.plane.origin.iter_mut().zip(by) {
                    *at += distance;
                }
                Edit::Replace(Item::Sketch(moved))
            }
        };
        Ok(self.commit("Move panel", in_drag.then_some(key), edit)?)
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
        let mut edits = vec![Edit::add(Item::Sketch(outline)), Edit::add(Item::Panel(copy))];
        // A copy of a divider runs between the same two panels, and slides along them.
        if let Some(span) = span_of(self.document(), id).copied() {
            let id = AttachmentId(self.allocate_id());
            edits.push(Edit::add(Item::Span(Span { id, panel: copy_id, ..span })));
        }
        self.apply_opening_stroke("Copy panel", Edit::Group(edits), key)?;
        Ok(copy_id)
    }

    /// Remove a panel, its outline if nothing else uses it, and anything
    /// chosen for its joints.
    pub fn delete_panel(&mut self, id: PanelId) -> Result<(), SessionError> {
        self.delete_panels(&[id])
    }

    /// Remove several panels as one undo step, each as [`History::delete_panel`] would.
    pub fn delete_panels(&mut self, ids: &[PanelId]) -> Result<(), SessionError> {
        let document = self.document();
        let mut going: Vec<PanelId> = Vec::new();
        for &id in ids {
            document.panel(id).ok_or(SessionError::NoSuchPanel)?;
            if !going.contains(&id) {
                going.push(id);
            }
        }
        if going.is_empty() {
            return Ok(());
        }
        let gone = |id: &PanelId| going.contains(id);
        let joints = document.joints.iter().filter(|j| gone(&j.a.panel) || gone(&j.b.panel));
        let mut edits: Vec<Edit> = joints.map(|j| Edit::Remove(ItemId::Joint(j.id))).collect();
        // A deleted wall lets go of its floor; a deleted floor lets go of its walls, which stay.
        let held = document.attachments.iter().filter(|a| gone(&a.panel) || gone(&a.to));
        edits.extend(held.map(|a| Edit::Remove(ItemId::Attachment(a.id))));
        // A deleted divider lets go; so does a divider that ran to a deleted panel, and it stays.
        let spans = document.spans.iter().filter(|s| gone(&s.panel) || s.between.iter().any(gone));
        edits.extend(spans.map(|s| Edit::Remove(ItemId::Span(s.id))));
        let mut sketches: Vec<SketchId> = Vec::new();
        for &id in &going {
            edits.push(Edit::Remove(ItemId::Panel(id)));
            let sketch = document.panel(id).expect("checked above").sketch;
            let still_used = document.panels.iter().any(|p| !gone(&p.id) && p.sketch == sketch);
            if !still_used && !sketches.contains(&sketch) {
                sketches.push(sketch);
            }
        }
        edits.extend(sketches.into_iter().map(|sketch| Edit::Remove(ItemId::Sketch(sketch))));
        let label = if going.len() == 1 { "Delete panel" } else { "Delete panels" };
        Ok(self.commit(label, None, Edit::Group(edits))?)
    }

    /// Give a panel a new name.
    pub fn rename_panel(&mut self, id: PanelId, name: &str) -> Result<(), SessionError> {
        let panel = self.document().panel(id).ok_or(SessionError::NoSuchPanel)?;
        let name = name.trim();
        if name.is_empty() {
            return Err(SessionError::NoName);
        }
        if panel.name == name {
            return Ok(());
        }
        // Parts are told apart by name on the cut sheet and in warnings.
        if self.document().panels.iter().any(|other| other.id != id && other.name == name) {
            return Err(SessionError::NameTaken(name.to_owned()));
        }
        let renamed = Panel { name: name.to_owned(), ..panel.clone() };
        Ok(self.apply("Rename panel", Edit::Replace(Item::Panel(renamed)))?)
    }

    /// Move several panels by the same distance, as one undo step. Panels that
    /// stand on a floor or between walls are left to follow whatever they
    /// hold on to: only the free panels among `ids` are moved. The first of
    /// `ids` names the drag when `in_drag` is set.
    pub fn move_panels(&mut self, ids: &[PanelId], by: [f64; 3], in_drag: bool) -> Result<(), SessionError> {
        if !by.iter().all(|v| v.is_finite()) {
            return Err(SessionError::BadMove);
        }
        let document = self.document();
        let mut edits = Vec::new();
        let mut key = None;
        let mut moved: Vec<SketchId> = Vec::new();
        for &id in ids {
            let panel = document.panel(id).ok_or(SessionError::NoSuchPanel)?;
            let sketch = document.sketch(panel.sketch).ok_or(SessionError::NoSuchPanel)?;
            key.get_or_insert(ItemId::Sketch(sketch.id));
            let held = attachment_of(document, id).is_some() || span_of(document, id).is_some();
            if held || moved.contains(&sketch.id) {
                continue;
            }
            moved.push(sketch.id);
            let mut placed = sketch.clone();
            for (at, distance) in placed.plane.origin.iter_mut().zip(by) {
                *at += distance;
            }
            edits.push(Edit::Replace(Item::Sketch(placed)));
        }
        let Some(key) = key else { return Ok(()) };
        if edits.is_empty() || by == [0.0; 3] {
            return Ok(());
        }
        Ok(self.commit("Move panels", in_drag.then_some(key), Edit::Group(edits))?)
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
        ExportError::Oversized(problem) => SessionError::Oversized(problem),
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
    fn moving_a_loose_panel_away_undoes_its_joint_and_moving_it_back_restores_it() {
        let mut h = new_design();
        h.add_panel([0.0, 0.0], [200.0, 120.0]).unwrap();
        h.end_stroke();
        let wall = h.add_panel_on(Plane::facing_front(0.0), [0.0, 0.0], [200.0, 80.0]).unwrap();
        h.end_stroke();
        let jointed = h.snapshot().scene;
        assert_eq!(jointed.joints.len(), 1);
        h.move_panel(wall, [0.0, -50.0, 0.0], false).unwrap();
        let apart = h.snapshot().scene;
        assert!(apart.joints.is_empty());
        // Both are plain rectangles again.
        assert_eq!((apart.panels[0].outline.len(), apart.panels[1].outline.len()), (4, 4));
        h.move_panel(wall, [0.0, 50.0, 0.0], false).unwrap();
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

    fn named(h: &History, name: &str) -> crate::PanelView {
        h.snapshot().scene.panels.into_iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no panel {name}"))
    }

    #[test]
    fn walls_raised_on_a_floor_make_the_same_box_the_box_tool_makes() {
        let mut drawn = new_design();
        drawn.add_box(tray(FloorFit::Under)).unwrap();
        drawn.end_stroke();

        let mut raised = new_design();
        let floor = raised.add_floor([0.0, 0.0], [200.0, 120.0]).unwrap();
        raised.end_stroke();
        let edges: Vec<EntityId> = raised.snapshot().scene.panels[0].edges.iter().map(|e| e.id).collect();
        let walls = raised.add_walls(floor, &edges, 40.0).unwrap();
        raised.set_walls_height(&walls, 60.0, true).unwrap();
        raised.set_walls_height(&walls, 80.0, true).unwrap();
        raised.end_stroke();
        assert_eq!(raised.undo_labels().collect::<Vec<_>>(), ["Draw panel", "Raise walls"]);

        // The same five panels, in the same places, with the same joints.
        let (a, b) = (drawn.snapshot().scene, raised.snapshot().scene);
        let place = |s: &Scene| -> Vec<_> { s.panels.iter().map(|p| (p.name.clone(), p.origin, p.normal, p.outline.clone())).collect() };
        let mut places = (place(&a), place(&b));
        places.0.sort_by(|x, y| x.0.cmp(&y.0));
        places.1.sort_by(|x, y| x.0.cmp(&y.0));
        assert_eq!(places.0, places.1);
        assert_eq!(b.joints.len(), 8);
        assert_eq!(raised.document().attachments.len(), 4);
        assert_eq!(drawn.document().attachments.len(), 4);
        // Each wall says which floor edge it stands on; the floor stands on nothing.
        assert!(b.panels[0].stands_on.is_none());
        let stood_on: Vec<EntityId> = b.panels[1..].iter().map(|p| p.stands_on.unwrap().edge).collect();
        assert_eq!(stood_on, edges);
        assert!(b.panels[1..].iter().all(|p| p.stands_on.unwrap().panel == floor));

        raised.undo();
        assert_eq!((raised.document().panels.len(), raised.document().attachments.len()), (1, 0));
        raised.redo();
        assert_eq!(raised.snapshot().scene, b);
    }

    #[test]
    fn a_wall_can_be_raised_on_one_edge_and_side_walls_fit_between_whatever_is_there() {
        let mut h = new_design();
        let floor = h.add_floor([0.0, 0.0], [200.0, 120.0]).unwrap();
        h.end_stroke();
        let edges: Vec<EntityId> = h.snapshot().scene.panels[0].edges.iter().map(|e| e.id).collect();
        // Edges run front, right, back, left.
        let (front, right, back, left) = (edges[0], edges[1], edges[2], edges[3]);

        // A left wall alone runs the floor's whole length.
        h.add_walls(floor, &[left], 50.0).unwrap();
        h.end_stroke();
        assert_eq!(named(&h, "Left wall").size, [120.0, 47.0]);
        // A back wall arrives: the left wall makes room for it.
        h.add_walls(floor, &[back], 50.0).unwrap();
        h.end_stroke();
        assert_eq!(named(&h, "Left wall").size, [117.0, 47.0]);
        assert_eq!(named(&h, "Back wall").size, [200.0, 47.0]);
        // Asking for all four raises only the two that are missing.
        let more = h.add_walls(floor, &[front, right, back, left], 50.0).unwrap();
        h.end_stroke();
        assert_eq!(more.len(), 2);
        assert_eq!(named(&h, "Left wall").size, [114.0, 47.0]);
        assert_eq!(h.snapshot().scene.joints.len(), 8);
        assert_eq!(h.add_walls(floor, &edges, 50.0).unwrap_err().to_string(), "That floor already has a wall on every edge chosen");
        // Deleting the front wall lets the side walls run forward again.
        let front_wall = named(&h, "Front wall").id;
        h.delete_panel(front_wall).unwrap();
        assert_eq!(named(&h, "Left wall").size, [117.0, 47.0]);
        assert_eq!(named(&h, "Right wall").size, [117.0, 47.0]);
        assert_eq!(h.document().attachments.len(), 3);
        h.undo();
        assert_eq!(named(&h, "Left wall").size, [114.0, 47.0]);
        assert_eq!(h.document().attachments.len(), 4);
    }

    #[test]
    fn walls_are_refused_where_they_cannot_stand() {
        let mut h = new_design();
        let upright = h.add_panel_on(Plane::facing_front(0.0), [0.0, 0.0], [100.0, 50.0]).unwrap();
        h.end_stroke();
        let edge = h.snapshot().scene.panels[0].edges[0].id;
        assert_eq!(h.add_walls(upright, &[edge], 50.0).unwrap_err().to_string(), "Walls can only be raised on a panel lying flat");
        let floor = h.add_floor([0.0, 100.0], [200.0, 220.0]).unwrap();
        h.end_stroke();
        let own = h.snapshot().scene.panels[1].edges[0].id;
        assert_eq!(h.add_walls(floor, &[edge], 50.0).unwrap_err().to_string(), "That edge no longer exists");
        assert_eq!(h.add_walls(floor, &[own], 3.0).unwrap_err().to_string(), "Box height must be more than the material thickness");
        assert_eq!(h.add_walls(floor, &[own], f64::NAN).unwrap_err().to_string(), "Box height must be more than the material thickness");
        assert_eq!(h.document().panels.len(), 2);
        assert_eq!(named(&h, "Floor").name, "Floor");
        let second = h.add_floor([300.0, 0.0], [400.0, 50.0]).unwrap();
        assert_eq!(h.document().panel(second).unwrap().name, "Floor 2");
    }

    /// A 200 × 120 × 80 box in 3 mm material.
    fn held_box() -> (History, [PanelId; 5]) {
        let mut h = new_design();
        let ids = h.add_box(tray(FloorFit::Under)).unwrap();
        h.end_stroke();
        (h, ids)
    }

    /// Every panel of a box lines up as the Box tool would have drawn it at this size.
    fn assert_is_box(h: &History, a: [f64; 2], b: [f64; 2], height: f64) {
        let thickness = h.document().materials[0].thickness;
        let parts = crate::boxes::parts(&BoxShape { a, b, height, floor: FloorFit::Under, raised: 0.0 }, thickness).unwrap();
        for (panel, part) in h.document().panels.iter().zip(&parts) {
            let sketch = h.document().sketch(panel.sketch).unwrap();
            let rect = rect_of(sketch).unwrap();
            // The floor may have been moved by its plane rather than redrawn.
            let (dx, dy) = if panel.name == "Floor" { (sketch.plane.origin[0], sketch.plane.origin[1]) } else { (0.0, 0.0) };
            let placed = Rect { min: [rect.min[0] + dx, rect.min[1] + dy], max: [rect.max[0] + dx, rect.max[1] + dy] };
            assert_eq!(placed, part.rect, "{}", panel.name);
            if panel.name != "Floor" {
                assert_eq!(sketch.plane, part.plane, "{}", panel.name);
            }
            assert_eq!(panel.thickness_side, part.side, "{}", panel.name);
        }
        assert_eq!(h.snapshot().scene.joints.len(), 8);
    }

    #[test]
    fn resizing_the_floor_takes_its_walls_along() {
        let (mut h, ids) = held_box();
        // Typed size, then a pulled edge.
        h.set_panel_size(ids[0], 260.0, 150.0).unwrap();
        assert_is_box(&h, [0.0, 0.0], [260.0, 150.0], 80.0);
        assert_eq!(h.next_undo(), Some("Resize panel"));
        let front = h.snapshot().scene.panels[0].edges[0].id;
        for y in [-10.0, -25.0, -40.0] {
            h.move_panel_edge(ids[0], front, [0.0, y], true).unwrap();
        }
        h.end_stroke();
        assert_is_box(&h, [0.0, -40.0], [260.0, 150.0], 80.0);
        // The whole drag, walls and all, is one undo step.
        h.undo();
        assert_is_box(&h, [0.0, 0.0], [260.0, 150.0], 80.0);
        h.undo();
        assert_is_box(&h, [0.0, 0.0], [200.0, 120.0], 80.0);
        h.redo();
        h.redo();
        assert_is_box(&h, [0.0, -40.0], [260.0, 150.0], 80.0);
    }

    #[test]
    fn moving_the_floor_moves_the_whole_box() {
        let (mut h, ids) = held_box();
        for by in [[10.0, 0.0, 0.0], [20.0, 5.0, 0.0], [25.0, 20.0, 0.0]] {
            h.move_panel(ids[0], by, true).unwrap();
        }
        h.end_stroke();
        assert_is_box(&h, [55.0, 25.0], [255.0, 145.0], 80.0);
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Draw box", "Move panel"]);
        // Lifted, the walls rise with it.
        h.move_panel(ids[0], [0.0, 0.0, 30.0], false).unwrap();
        assert_eq!(named(&h, "Front wall").outline[0][1], 33.0);
        assert_eq!(named(&h, "Left wall").size, [114.0, 77.0]);
        h.undo();
        h.undo();
        assert_is_box(&h, [0.0, 0.0], [200.0, 120.0], 80.0);
    }

    #[test]
    fn pulling_a_wall_takes_the_floor_and_its_neighbours_along() {
        let (mut h, ids) = held_box();
        let (front, right) = (ids[1], ids[4]);
        // Moving the right wall outward widens the box. Sideways and upward do nothing.
        h.move_panel(right, [30.0, 55.0, 12.0], false).unwrap();
        assert_is_box(&h, [0.0, 0.0], [230.0, 120.0], 80.0);
        h.move_panel(right, [0.0, 55.0, 12.0], false).unwrap();
        assert_eq!(h.undo_labels().count(), 2, "a move that goes nowhere is not an edit");
        // Moving the front wall back makes the box shorter, front to back.
        h.move_panel(front, [0.0, 20.0, 0.0], false).unwrap();
        assert_is_box(&h, [0.0, 20.0], [230.0, 120.0], 80.0);

        // Pulling the front wall's right end takes the right wall and the floor with it.
        let edges = named(&h, "Front wall").edges;
        h.move_panel_edge(front, edges[1].id, [250.0, 0.0], false).unwrap();
        assert_is_box(&h, [0.0, 20.0], [250.0, 120.0], 80.0);
        // Its top edge only makes that wall taller; its foot stays on the floor.
        h.move_panel_edge(front, edges[2].id, [0.0, 100.0], false).unwrap();
        assert_eq!(named(&h, "Front wall").size, [250.0, 97.0]);
        assert_eq!(named(&h, "Back wall").size, [250.0, 77.0]);
        h.move_panel_edge(front, edges[0].id, [0.0, -20.0], false).unwrap();
        assert_eq!(named(&h, "Front wall").outline[0][1], 3.0);
        // A typed size works the same way: width through the floor, length as its own height.
        h.set_panel_size(ids[3], 150.0, 50.0).unwrap();
        assert_eq!(named(&h, "Left wall").size, [150.0, 50.0]);
        assert_eq!(named(&h, "Floor").size, [250.0, 156.0]);
        assert_eq!(named(&h, "Right wall").size, [150.0, 77.0]);
    }

    #[test]
    fn a_box_keeps_its_height_whatever_its_floor_is_cut_from() {
        // A 200 × 120 × 80 box with a divider each way, all in 3 mm.
        let shape = crate::boxes::BoxShape { a: [0.0, 0.0], b: [200.0, 120.0], height: 80.0, floor: Default::default(), raised: 0.0 };
        let mut h = crate::sample::divided_box(shape, 3.0, 0.15, 1, 1).unwrap();
        let ids: Vec<PanelId> = h.document().panels.iter().map(|p| p.id).collect();
        let top = |h: &History, id: PanelId| crate::joints::space_of(h.document(), id).unwrap().1[2];
        let like = crate::library::LibraryEntry::of(&h.document().materials[0]);
        // The walls end 80 above the ground; the sample's dividers are lower.
        let tops: Vec<f64> = ids.iter().map(|&id| top(&h, id)).collect();
        assert_eq!(tops[1], 80.0);
        for thickness in [6.0, 1.5, 12.0, 3.0] {
            let entry = crate::library::LibraryEntry { name: format!("Floor {thickness}"), thickness, ..like.clone() };
            let stock = h.add_material(&entry).unwrap();
            h.set_panels_material(&ids[..1], stock).unwrap();
            // Every wall and both dividers end where they did, standing on the floor.
            for (&id, &was) in ids.iter().zip(&tops).skip(1) {
                assert_eq!(top(&h, id), was, "{}", h.document().panel(id).unwrap().name);
                assert_eq!(crate::joints::space_of(h.document(), id).unwrap().0[2], thickness);
            }
            // A 12 mm floor leaves the crossing divider's foot no room for a tab
            // beside its half-lap slot, which the app says; the rest joint cleanly.
            let problems = h.snapshot().scene.joints.iter().filter(|j| j.problem.is_some()).count();
            assert_eq!(problems, usize::from(thickness == 12.0), "floor {thickness}");
        }
        // Re-measuring the floor's own material does the same.
        let stock = h.document().panels[0].material;
        h.set_material_numbers(stock, 2.7, 0.15).unwrap();
        assert!(ids.iter().zip(&tops).skip(1).all(|(&id, &was)| (top(&h, id) - was).abs() < 1e-9));
        assert_eq!(h.next_undo(), Some("Change thickness"));
        h.undo().unwrap();
        assert!(ids.iter().zip(&tops).skip(1).all(|(&id, &was)| top(&h, id) == was));
        assert!(ids[1..].iter().all(|&id| crate::joints::space_of(h.document(), id).unwrap().0[2] == 3.0));

        // Moving the floor or resizing it is not a change of thickness: walls keep their height.
        let wall_height = named(&h, "Front wall").size[1];
        h.set_panel_size(ids[0], 220.0, 120.0).unwrap();
        assert_eq!(named(&h, "Front wall").size, [220.0, wall_height]);

        // A floor as thick as the box is tall is refused, and nothing changes.
        let slab = crate::library::LibraryEntry { name: "Slab".into(), thickness: 80.0, ..like };
        let slab = h.add_material(&slab).unwrap();
        assert_eq!(
            h.set_panels_material(&ids[..1], slab).unwrap_err().to_string(),
            "The floor would be as thick as the box is tall. Make the box taller first"
        );
        assert_eq!(top(&h, ids[1]), 80.0);
    }

    #[test]
    fn a_thicker_material_rebuilds_the_box_around_the_same_outside() {
        let (mut h, _) = held_box();
        let material = h.document().materials[0].id;
        for thickness in [6.0, 1.5, 12.0] {
            h.set_material_numbers(material, thickness, 0.15).unwrap();
            // The floor and the walls' outside faces stay put; walls stand on the new floor
            // and the side walls fit between the new front and back. The box stays 80 tall:
            // what the floor gains in thickness its walls lose in height.
            assert_eq!(named(&h, "Floor").size, [200.0, 120.0]);
            assert_eq!(named(&h, "Front wall").outline[0][1], thickness);
            assert_eq!(named(&h, "Left wall").size[0], 120.0 - 2.0 * thickness);
            assert_eq!(named(&h, "Left wall").size[1], 80.0 - thickness);
            assert_eq!(named(&h, "Front wall").size[1], 80.0 - thickness);
            assert_eq!(h.snapshot().scene.joints.len(), 8);
            assert!(h.snapshot().flat.warnings.is_empty());
        }
        h.undo();
        h.undo();
        h.undo();
        assert_is_box(&h, [0.0, 0.0], [200.0, 120.0], 80.0);
        // A floor too small for its walls is refused, and nothing changes.
        let before = h.document().clone();
        assert_eq!(h.set_material_numbers(material, 70.0, 0.15).unwrap_err().to_string(), "The floor would be too small for its walls");
        assert_eq!(h.document(), &before);
    }

    #[test]
    fn a_copied_wall_is_free_and_a_deleted_floor_frees_its_walls() {
        let (mut h, ids) = held_box();
        let copy = h.copy_panel(ids[1]).unwrap();
        h.move_panel(copy, [0.0, -40.0, 0.0], true).unwrap();
        h.end_stroke();
        assert_eq!(named(&h, "Front wall 2").origin[1], -37.0);
        assert_is_box(&h, [0.0, 0.0], [200.0, 120.0], 80.0);
        h.delete_panel(copy).unwrap();

        h.delete_panel(ids[0]).unwrap();
        assert!(h.document().attachments.is_empty());
        assert_eq!(h.document().panels.len(), 4);
        // The walls now move freely.
        h.move_panel(ids[1], [0.0, -40.0, 7.0], false).unwrap();
        assert_eq!(named(&h, "Front wall").origin, [0.0, -37.0, 7.0]);
        h.undo();
        h.undo();
        assert_is_box(&h, [0.0, 0.0], [200.0, 120.0], 80.0);
        let text = crate::file::to_json(h.document()).unwrap();
        assert_eq!(&crate::file::from_json(&text).unwrap(), h.document());
    }

    #[test]
    fn floor_and_wall_requests_arrive_as_json() {
        let mut h = new_design();
        let s = h.request(serde_json::from_str(r#"{"command":"add_floor","args":{"a":[0,0],"b":[200,120]}}"#).unwrap()).unwrap();
        h.request(Request::EndStroke).unwrap();
        let (floor, edges) = (s.scene.panels[0].id, s.scene.panels[0].edges.iter().map(|e| e.id.to_string()).collect::<Vec<_>>());
        let raise = format!(r#"{{"command":"add_walls","args":{{"floor":{floor},"edges":[{}],"height":40}}}}"#, edges.join(","));
        let s = h.request(serde_json::from_str(&raise).unwrap()).unwrap();
        assert_eq!(s.scene.panels.len(), 5);
        let walls: Vec<String> = s.scene.panels[1..].iter().map(|p| p.id.to_string()).collect();
        let taller = format!(r#"{{"command":"set_walls_height","args":{{"panels":[{}],"height":80,"in_drag":true}}}}"#, walls.join(","));
        let s = h.request(serde_json::from_str(&taller).unwrap()).unwrap();
        assert_eq!(s.scene.panels[1].size[1], 77.0);
        assert_eq!(s.undo.as_deref(), Some("Raise walls"));
        assert!(h.cancel_stroke());
        assert_eq!(h.snapshot().scene.panels.len(), 1);
    }

    /// A 200 × 120 × 80 box in 3 mm material with one divider across it, pressed on the left wall 40 mm back.
    fn divided() -> (History, [PanelId; 5], PanelId) {
        let (mut h, ids) = held_box();
        let divider = h.add_divider(ids[3], [3.0, 40.0, 30.0]).unwrap();
        h.end_stroke();
        (h, ids, divider)
    }

    #[test]
    fn a_divider_reaches_from_the_pressed_wall_to_the_one_facing_it() {
        let (h, ids, divider) = divided();
        let view = named(&h, "Divider");
        assert_eq!(view.id, divider);
        // It runs between the side walls' inner faces, stands on the floor and is as high as the walls.
        assert_eq!(view.size, [194.0, 77.0]);
        assert_eq!((view.origin, view.normal), ([0.0, 41.5, 0.0], [0.0, -1.0, 0.0]));
        assert_eq!(view.outline.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min), 0.0, "its tabs reach the floor's underside");
        let place = view.divides.unwrap();
        assert_eq!((place.between, place.across, place.keeps_share), ([ids[3], ids[4]], 1, false));
        // Its middle is where the wall was pressed: 40 mm back, so its face is 35.5 mm into a 114 mm space.
        assert_eq!((place.distance, place.room), (35.5, 114.0));
        // It is jointed into the floor and both walls with tabs and slots.
        let scene = h.snapshot().scene;
        let its: Vec<_> = scene.joints.iter().filter(|j| j.panels[0] == divider).collect();
        assert_eq!(its.len(), 3);
        assert!(its.iter().all(|j| j.kind == crate::joints::Made::TabSlot));
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Draw box", "Add divider"]);
        assert!(h.snapshot().flat.warnings.is_empty());

        // Pressing the front wall instead gives one running front to back.
        let mut h = held_box().0;
        let front = h.document().panels[1].id;
        h.add_divider(front, [80.0, 3.0, 30.0]).unwrap();
        let view = named(&h, "Divider");
        assert_eq!((view.size, view.normal), ([114.0, 77.0], [1.0, 0.0, 0.0]));
        assert_eq!(view.origin[0], 78.5);
        // The space runs between the side walls' inner faces, not the box's outside.
        assert_eq!((view.divides.unwrap().distance, view.divides.unwrap().room), (75.5, 194.0));
    }

    #[test]
    fn a_divider_snaps_to_even_shares_and_then_keeps_its_share() {
        let (mut h, ids, divider) = divided();
        // Dragged to within reach of the middle of the box.
        let snaps = h.set_divider_at(divider, 61.2, Some(2.0), true).unwrap();
        assert_eq!((snaps.len(), snaps[0].alignment), (1, Alignment::Centered));
        assert_eq!(named(&h, "Divider").origin[1], 61.5);
        assert!(named(&h, "Divider").divides.unwrap().keeps_share);
        // A third of the way back: 3 + 114 / 3 = 41.
        let snaps = h.set_divider_at(divider, 40.0, Some(2.0), true).unwrap();
        assert_eq!((snaps[0].alignment, snaps[0].name.as_str()), (Alignment::Even, "1/3"));
        assert_eq!(named(&h, "Divider").origin[1], 42.5);
        h.end_stroke();
        assert_eq!(h.undo_labels().collect::<Vec<_>>(), ["Draw box", "Add divider", "Move divider"]);

        // The box grows from 120 to 180 long: the divider is still a third of the way back.
        h.set_panel_size(ids[0], 200.0, 180.0).unwrap();
        let view = named(&h, "Divider");
        assert_eq!(view.origin[1], 3.0 + 174.0 / 3.0 + 1.5);
        assert_eq!(view.size, [194.0, 77.0]);
        // And wider: it gets longer to keep reaching both walls.
        h.set_panel_size(ids[0], 260.0, 180.0).unwrap();
        assert_eq!(named(&h, "Divider").size, [254.0, 77.0]);
        assert_eq!(h.snapshot().scene.joints.iter().filter(|j| j.panels[0] == divider).count(), 3);

        // Out of reach of any share, it keeps its distance instead.
        let snaps = h.set_divider_at(divider, 50.0, Some(2.0), false).unwrap();
        assert!(snaps.is_empty());
        let place = named(&h, "Divider").divides.unwrap();
        assert_eq!((place.distance, place.keeps_share), (45.5, false));
        h.set_panel_size(ids[0], 260.0, 300.0).unwrap();
        assert_eq!(named(&h, "Divider").divides.unwrap().distance, 45.5);
    }

    #[test]
    fn a_divider_can_only_slide_and_change_height() {
        let (mut h, _, divider) = divided();
        // The Move tool: only the part along the walls counts, and it stops at the ends.
        h.move_panel(divider, [50.0, 20.0, 9.0], false).unwrap();
        assert_eq!(named(&h, "Divider").origin, [0.0, 61.5, 0.0]);
        h.move_panel(divider, [50.0, 0.0, 9.0], false).unwrap();
        assert_eq!(h.undo_labels().count(), 3, "a move across or up goes nowhere");
        h.move_panel(divider, [0.0, 500.0, 0.0], false).unwrap();
        assert_eq!(named(&h, "Divider").divides.unwrap().distance, 111.0);
        h.undo();
        // Its top edge sets its height; its ends and foot do not move.
        let edges = named(&h, "Divider").edges;
        h.move_panel_edge(divider, edges[2].id, [0.0, 43.0], false).unwrap();
        assert_eq!(named(&h, "Divider").size, [194.0, 40.0]);
        h.move_panel_edge(divider, edges[1].id, [150.0, 0.0], false).unwrap();
        h.move_panel_edge(divider, edges[0].id, [0.0, 20.0], false).unwrap();
        assert_eq!(named(&h, "Divider").size, [194.0, 40.0]);
        h.set_panel_size(divider, 50.0, 55.0).unwrap();
        assert_eq!(named(&h, "Divider").size, [194.0, 55.0]);

        // A typed place, kept as a distance or as a share.
        h.set_divider_place(divider, 40.0, false).unwrap();
        assert_eq!(named(&h, "Divider").origin[1], 46.0);
        h.set_divider_place(divider, 55.5, true).unwrap();
        let place = named(&h, "Divider").divides.unwrap();
        assert_eq!((place.distance, place.keeps_share), (55.5, true));
        assert_eq!(h.set_divider_place(divider, 112.0, false).unwrap_err().to_string(), "That would put the divider outside the space it divides");
        assert_eq!(h.set_divider_place(divider, -1.0, false).unwrap_err().to_string(), "That would put the divider outside the space it divides");
    }

    #[test]
    fn dividers_are_copied_freed_and_run_between_each_other() {
        let (mut h, ids, divider) = divided();
        // A copy is held between the same walls and slides like the first.
        let copy = h.copy_panel(divider).unwrap();
        h.move_panel(copy, [0.0, 38.0, 0.0], true).unwrap();
        h.end_stroke();
        assert_eq!(named(&h, "Divider 2").origin[1], 79.5);
        assert_eq!(named(&h, "Divider").origin[1], 41.5);
        assert_eq!(h.document().spans.len(), 2);

        // A short divider pressed on the first one's back face reaches the second, not the back wall.
        let short = h.add_divider(divider, [100.0, 41.5, 30.0]).unwrap();
        h.end_stroke();
        let view = named(&h, "Divider 3");
        assert_eq!(view.divides.unwrap().between, [divider, copy]);
        assert_eq!((view.size, view.normal), ([35.0, 77.0], [1.0, 0.0, 0.0]));
        // Sliding the second divider back stretches the short one, which follows both.
        h.move_panel(copy, [0.0, 10.0, 0.0], false).unwrap();
        assert_eq!(named(&h, "Divider 3").size, [45.0, 77.0]);
        h.undo();
        assert_eq!(named(&h, "Divider 3").size, [35.0, 77.0]);

        // Deleting the second divider frees the short one; it stays where it was.
        h.delete_panel(copy).unwrap();
        assert_eq!(h.document().spans.iter().map(|s| s.panel).collect::<Vec<_>>(), [divider]);
        assert!(named(&h, "Divider 3").divides.is_none());
        assert_eq!(named(&h, "Divider 3").size, [35.0, 77.0]);
        h.undo();
        assert_eq!(h.document().spans.len(), 3);
        // Deleting a side wall frees the first divider too.
        h.delete_panel(ids[4]).unwrap();
        assert!(named(&h, "Divider").divides.is_none());
        h.undo();
        let _ = short;
        let text = crate::file::to_json(h.document()).unwrap();
        assert_eq!(&crate::file::from_json(&text).unwrap(), h.document());
    }

    #[test]
    fn a_divider_needs_an_upright_panel_with_another_facing_it() {
        let (mut h, ids) = held_box();
        assert_eq!(h.add_divider(ids[0], [50.0, 50.0, 3.0]).unwrap_err().to_string(), "Press an upright panel to stand a divider against it");
        // A lone upright panel has nothing facing it.
        let lone = h.add_panel_on(Plane::facing_front(300.0), [300.0, 0.0], [400.0, 50.0]).unwrap();
        h.end_stroke();
        assert_eq!(h.add_divider(lone, [350.0, 300.0, 20.0]).unwrap_err().to_string(), "There is no panel facing that one for a divider to reach");
        // Pressed from outside the box, the divider still goes inside it.
        let before = h.document().panels.len();
        h.add_divider(ids[1], [100.0, 0.0, 30.0]).unwrap();
        h.end_stroke();
        assert_eq!(h.document().panels.len(), before + 1);
        assert_eq!(named(&h, "Divider").divides.unwrap().between, [ids[1], ids[2]]);
        // A thicker material moves every divider with the walls, and takes
        // what the floor gained out of its height, so its top stays level with theirs.
        let material = h.document().materials[0].id;
        h.set_material_numbers(material, 6.0, 0.15).unwrap();
        assert_eq!(named(&h, "Divider").size, [108.0, 74.0]);
        assert_eq!(h.set_divider_at(lone, 10.0, None, false).unwrap_err().to_string(), "That panel is not a divider held between two others");
    }

    #[test]
    fn divider_requests_arrive_as_json() {
        let (mut h, ids) = held_box();
        let add = format!(r#"{{"command":"add_divider","args":{{"from":{},"point":[3,40,30]}}}}"#, ids[3]);
        let s = h.request(serde_json::from_str(&add).unwrap()).unwrap();
        let divider = s.scene.panels[5].id;
        let slide = format!(r#"{{"command":"set_divider_at","args":{{"id":{divider},"at":59,"snap":3,"in_drag":true}}}}"#);
        let s = h.request(serde_json::from_str(&slide).unwrap()).unwrap();
        assert_eq!(serde_json::to_value(&s.snaps).unwrap()[0]["alignment"], "centered");
        assert_eq!(serde_json::to_value(s.scene.panels[5].divides).unwrap(), serde_json::json!({ "between": [ids[3], ids[4]], "across": 1, "distance": 55.5, "room": 114.0, "keeps_share": true }));
        assert_eq!(s.undo.as_deref(), Some("Add divider"));
        // The Move tool's request slides it and snaps the same way.
        let moved = format!(r#"{{"command":"move_panel","args":{{"id":{divider},"by":[0,-19.5,0],"snap":2,"in_drag":true}}}}"#);
        let s = h.request(serde_json::from_str(&moved).unwrap()).unwrap();
        assert_eq!(s.snaps[0].name, "1/3");
        let place = format!(r#"{{"command":"set_divider_place","args":{{"id":{divider},"distance":20,"keep_share":false}}}}"#);
        let s = h.request(serde_json::from_str(&place).unwrap()).unwrap();
        assert_eq!(s.scene.panels[5].origin[1], 26.0);
    }

    #[test]
    fn a_panel_is_renamed_and_its_joints_and_warnings_use_the_new_name() {
        let (mut h, ids) = held_box();
        h.rename_panel(ids[1], "  Drawer front ").unwrap();
        assert_eq!(named(&h, "Drawer front").id, ids[1]);
        assert_eq!(h.next_undo(), Some("Rename panel"));
        assert!(
            h.snapshot()
                .scene
                .joints
                .iter()
                .any(|j| j.names == ["Drawer front", "Floor"])
        );
        h.rename_panel(ids[1], "Drawer front").unwrap();
        assert_eq!(
            h.undo_labels().count(),
            2,
            "the same name again is not an edit"
        );
        assert_eq!(
            h.rename_panel(ids[1], "   ").unwrap_err().to_string(),
            "A panel needs a name"
        );
        let other = h.document().panel(ids[0]).unwrap().name.clone();
        assert_eq!(
            h.rename_panel(ids[1], &other).unwrap_err().to_string(),
            format!("Another panel is already called {other}")
        );
        assert!(matches!(
            h.rename_panel(PanelId(999), "x"),
            Err(SessionError::NoSuchPanel)
        ));
        h.undo();
        assert_eq!(named(&h, "Front wall").id, ids[1]);
        let rename = format!(
            r#"{{"command":"rename_panel","args":{{"id":{},"name":"Lid"}}}}"#,
            ids[0]
        );
        assert_eq!(
            h.request(serde_json::from_str(&rename).unwrap())
                .unwrap()
                .scene
                .panels[0]
                .name,
            "Lid"
        );
    }

    #[test]
    fn several_panels_are_deleted_as_one_undo_step() {
        let (mut h, ids, divider) = divided();
        let before = h.document().clone();
        h.delete_panels(&[ids[1], divider, ids[1]]).unwrap();
        assert_eq!(h.next_undo(), Some("Delete panels"));
        assert_eq!(
            (
                h.document().panels.len(),
                h.document().attachments.len(),
                h.document().spans.len()
            ),
            (4, 3, 0)
        );
        assert_eq!(h.document().sketches.len(), 4);
        // The side walls run forward again now the front wall is gone.
        assert_eq!(named(&h, "Left wall").size, [117.0, 77.0]);
        h.undo();
        assert_eq!(h.document(), &before);
        // One unknown panel refuses the lot.
        assert!(matches!(
            h.delete_panels(&[ids[1], PanelId(999)]),
            Err(SessionError::NoSuchPanel)
        ));
        assert_eq!(h.document(), &before);
        h.delete_panels(&[]).unwrap();
        let request = format!(
            r#"{{"command":"delete_panels","args":{{"ids":[{},{}]}}}}"#,
            ids[0], ids[2]
        );
        assert_eq!(
            h.request(serde_json::from_str(&request).unwrap())
                .unwrap()
                .scene
                .panels
                .len(),
            4
        );
    }

    #[test]
    fn several_panels_move_together_and_held_ones_follow_what_holds_them() {
        let (mut h, ids, divider) = divided();
        let a = h.add_panel([300.0, 0.0], [350.0, 40.0]).unwrap();
        h.end_stroke();
        let b = h
            .add_panel_on(Plane::facing_front(100.0), [300.0, 0.0], [350.0, 30.0])
            .unwrap();
        h.end_stroke();
        // Two loose panels, dragged as one.
        for by in [[5.0, 0.0, 0.0], [10.0, 10.0, 0.0]] {
            h.move_panels(&[a, b], by, true).unwrap();
        }
        h.end_stroke();
        assert_eq!(named(&h, "Panel 1").origin, [15.0, 10.0, 0.0]);
        assert_eq!(named(&h, "Panel 2").origin, [15.0, 110.0, 0.0]);
        assert_eq!(h.next_undo(), Some("Move panels"));
        h.undo();
        assert_eq!(named(&h, "Panel 2").origin, [0.0, 100.0, 0.0]);

        // The whole box selected: the floor moves, and walls and divider follow it rather than moving twice.
        let everything: Vec<PanelId> = ids.iter().copied().chain([divider, a]).collect();
        h.move_panels(&everything, [40.0, 20.0, 0.0], false)
            .unwrap();
        assert_eq!(named(&h, "Floor").origin, [40.0, 20.0, 0.0]);
        assert_eq!(
            (
                named(&h, "Front wall").origin[1],
                named(&h, "Right wall").origin[0]
            ),
            (23.0, 237.0)
        );
        assert_eq!(h.snapshot().scene.joints.len(), 11);
        assert_eq!(named(&h, "Divider").origin[1], 61.5);
        assert_eq!(named(&h, "Panel 1").origin, [40.0, 20.0, 0.0]);
        // Only held panels selected: nothing to move.
        let count = h.undo_labels().count();
        h.move_panels(&[ids[1], divider], [10.0, 10.0, 0.0], false)
            .unwrap();
        assert_eq!(h.undo_labels().count(), count);
        // As a request, the first panel is the one that snaps.
        let request = format!(
            r#"{{"command":"move_panels","args":{{"ids":[{a},{b}],"by":[-98.5,0,0],"snap":3,"in_drag":false}}}}"#
        );
        let s = h.request(serde_json::from_str(&request).unwrap()).unwrap();
        assert_eq!(
            named(&h, "Panel 1").outline[0][0] + named(&h, "Panel 1").origin[0],
            240.0,
            "against the box's right side"
        );
        assert_eq!(s.snaps[0].alignment, Alignment::Touching);
    }

    #[test]
    fn materials_are_added_renamed_and_deleted_and_new_panels_use_the_one_picked() {
        let mut h = new_design();
        let birch = h.document().materials[0].id;
        h.add_panel([0.0, 0.0], [50.0, 50.0]).unwrap();
        h.end_stroke();

        // A new material starts as a copy of the one being drawn in, and is drawn in next.
        let copy = h.add_material_like(None).unwrap();
        assert_eq!(h.document().material(copy).unwrap().name, "Birch ply 2");
        assert_eq!(h.snapshot().drawing_material, Some(copy));
        assert_eq!(h.add_material_like(Some(copy)).map(|id| h.document().material(id).unwrap().name.clone()).unwrap(), "Birch ply 3");
        h.use_material(copy).unwrap();
        let lid = h.add_panel([60.0, 0.0], [90.0, 50.0]).unwrap();
        h.end_stroke();
        assert_eq!(h.document().panel(lid).unwrap().material, copy);

        h.rename_material(copy, " MDF ").unwrap();
        assert_eq!(h.next_undo(), Some("Rename material"));
        assert_eq!(named(&h, "Panel 2").material, "MDF");
        assert_eq!(h.rename_material(copy, "Birch ply").unwrap_err().to_string(), "Another material is already called Birch ply");
        assert_eq!(h.rename_material(copy, "  ").unwrap_err().to_string(), "A material needs a name");

        // A material with panels cut from it stays; so does the last one.
        assert_eq!(h.delete_material(copy).unwrap_err().to_string(), "MDF is still used by Panel 2. Give it another material first");
        h.set_panels_material(&[lid], birch).unwrap();
        assert_eq!(h.delete_material(birch).unwrap_err().to_string(), "Birch ply is still used by Panel 1 and 1 more. Give them another material first");
        h.delete_material(copy).unwrap();
        assert_eq!(h.snapshot().drawing_material, Some(birch), "with the picked one gone, the first is drawn in");
        let third = h.document().materials[1].id;
        h.delete_material(third).unwrap();
        h.set_panels_material(&[], birch).unwrap();
        let mut empty = new_design();
        let only = empty.document().materials[0].id;
        assert_eq!(empty.delete_material(only).unwrap_err().to_string(), "A design needs at least one material");
        assert!(matches!(empty.use_material(MaterialId(999)), Err(SessionError::NoSuchMaterial)));
    }

    #[test]
    fn panels_change_material_as_one_step_and_what_stands_on_them_follows() {
        let (mut h, ids) = held_box();
        let before = h.undo_labels().count();
        let mut thick = crate::library::LibraryEntry::of(&h.document().materials[0]);
        (thick.name, thick.thickness) = ("MDF".into(), 6.0);
        let mdf = h.add_material(&thick).unwrap();
        let space = |h: &History, id: PanelId| crate::joints::space_of(h.document(), id).unwrap();

        // A thicker floor grows upward from the ground. Its walls stand on top
        // of it and are that much shorter, so the box is as tall as it was.
        let tall = space(&h, ids[1]).1[2];
        h.set_panels_material(&[ids[0], ids[0]], mdf).unwrap();
        assert_eq!(h.next_undo(), Some("Change material"));
        assert_eq!(h.undo_labels().count(), before + 2, "adding the material, then one step for the change");
        assert_eq!((space(&h, ids[0]).0[2], space(&h, ids[0]).1[2]), (0.0, 6.0));
        assert!(ids[1..].iter().all(|&wall| (space(&h, wall).0[2], space(&h, wall).1[2]) == (6.0, tall)));
        // Back to the thinner floor, the walls are as tall as they were; one undo does the same.
        let birch = h.document().materials[0].id;
        h.set_panels_material(&[ids[0]], birch).unwrap();
        assert!(ids[1..].iter().all(|&wall| (space(&h, wall).0[2], space(&h, wall).1[2]) == (3.0, tall)));
        h.undo().unwrap();
        assert!(ids[1..].iter().all(|&wall| (space(&h, wall).0[2], space(&h, wall).1[2]) == (6.0, tall)));
        // Walls of another material do not change a box's height at all.
        h.set_panels_material(&ids[3..4], mdf).unwrap();
        assert_eq!(space(&h, ids[3]).1[2], tall);
        h.undo().unwrap();

        // Thicker front and back walls grow inward, and the side walls fit between them.
        let outside = (space(&h, ids[1]).0[1], space(&h, ids[2]).1[1]);
        h.set_panels_material(&ids[1..3], mdf).unwrap();
        assert_eq!((space(&h, ids[1]).0[1], space(&h, ids[2]).1[1]), outside, "the box's outside holds");
        assert_eq!(space(&h, ids[3]).0[1], outside.0 + 6.0);
        assert_eq!(space(&h, ids[3]).1[1], outside.1 - 6.0);
        assert!(h.snapshot().scene.joints.iter().all(|j| j.problem.is_none()));
        // Each material's parts are laid out on its own sheets.
        let flat = h.snapshot().flat;
        let on = |name: &str| flat.sheets.iter().filter(|s| s.material == name).map(|s| s.parts.len()).sum::<usize>();
        assert_eq!((on("MDF"), on("Birch ply")), (3, 2));

        h.undo().unwrap();
        assert_eq!(space(&h, ids[3]).0[1], outside.0 + 3.0);
        assert!(matches!(h.set_panels_material(&[PanelId(999)], mdf), Err(SessionError::NoSuchPanel)));
        assert!(matches!(h.set_panels_material(&ids, MaterialId(999)), Err(SessionError::NoSuchMaterial)));
    }

    #[test]
    fn a_material_kept_in_the_library_can_be_copied_into_another_design() {
        let seller = crate::license::testing::Seller::new();
        let mut app = app_first_run_on("2026-11-28", &seller);
        let s = app.request(Request::Snapshot).unwrap();
        assert!(s.library.is_empty());
        let birch = s.design.materials[0].id;
        app.request(Request::SetMaterialNumbers { id: birch, thickness: 2.8, kerf: 0.12 }).unwrap();
        let s = app.request(Request::SaveMaterialToLibrary { id: birch }).unwrap();
        assert_eq!(s.library.len(), 1);
        assert_eq!((s.library[0].name.as_str(), s.library[0].thickness, s.library[0].kerf), ("Birch ply", 2.8, 0.12));
        assert!(!s.design.modified || s.design.undo.as_deref() == Some("Change material"), "keeping a copy does not change the design");

        // A new design starts with its own Birch ply, so the library's comes in under a free name.
        app.request(Request::New).unwrap();
        let s = app.request(Request::AddMaterialFromLibrary { name: "Birch ply".into() }).unwrap();
        let added = s.design.materials.last().unwrap();
        assert_eq!((added.name.as_str(), added.thickness), ("Birch ply 2", 2.8));
        assert_eq!(s.design.drawing_material, Some(added.id));
        assert_eq!(s.design.undo.as_deref(), Some("Add material"));

        // Re-measuring the design's copy leaves the library's alone until it is saved again.
        let s = app.request(Request::SetMaterialNumbers { id: added.id, thickness: 3.1, kerf: 0.12 }).unwrap();
        assert_eq!(s.library[0].thickness, 2.8);
        assert_eq!(
            app.request(Request::AddMaterialFromLibrary { name: "Oak".into() }).unwrap_err(),
            "The library has no material called Oak"
        );
        let s = app.request(Request::RemoveMaterialFromLibrary { name: "Birch ply".into() }).unwrap();
        assert!(s.library.is_empty());
        assert_eq!(s.design.materials.len(), 2, "the design keeps its copy");
        assert_eq!(serde_json::to_value(&s).unwrap()["library"], serde_json::json!([]));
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

    #[test]
    fn a_cut_fit_test_sets_the_kerf_and_the_fits_in_one_step() {
        let mut h = new_design();
        let birch = h.document().materials[0].id;
        let before = h.undo_labels().count();
        // The tab first goes into the fifth kerf slot and the seventh thickness slot.
        h.apply_fit_test(birch, Some(5), Some(7)).unwrap();
        let m = h.document().material(birch).unwrap().clone();
        assert!((m.kerf - 0.2).abs() < 1e-12);
        // That slot is drawn 0.1 under the typed thickness and comes out 0.2 wider.
        assert_eq!((m.press_clearance, m.joint_clearance, m.loose_clearance), (0.05, 0.1, 0.15));
        assert_eq!((h.undo_labels().count(), h.next_undo()), (before + 1, Some("Apply fit test")));

        // One row alone leaves the other's numbers as they are; the thickness row uses the kerf in hand.
        h.apply_fit_test(birch, None, Some(5)).unwrap();
        let m = h.document().material(birch).unwrap();
        assert_eq!((m.kerf, m.joint_clearance), (0.2, 0.0));
        h.apply_fit_test(birch, None, None).unwrap();
        assert_eq!(
            h.apply_fit_test(birch, Some(10), None).unwrap_err().to_string(),
            "The kerf row has no slot 10. Count from 1 at the end with the cut-off corner, up to 9"
        );
        assert_eq!(
            h.apply_fit_test(birch, None, Some(0)).unwrap_err().to_string(),
            "The thickness row has no slot 0. Count from 1 at the end with the cut-off corner, up to 13"
        );
        assert!(matches!(h.apply_fit_test(MaterialId(999), Some(1), None), Err(SessionError::NoSuchMaterial)));
    }

    #[test]
    fn the_fit_test_strip_is_written_for_cutting_and_is_locked_with_export() {
        let seller = crate::license::testing::Seller::new();
        let mut trial = app_first_run_on("2026-12-01", &seller);
        let s = trial.request(Request::Snapshot).unwrap();
        let birch = s.design.materials[0].id;
        assert_eq!(s.design.fit_strip.as_ref().map(|strip| (strip.kerf_slots.len(), strip.thickness_slots.len())), Some((9, 13)));
        let path = temp("fit-test.svg");
        trial.request(Request::ExportFitTest { id: birch, path: path.clone(), format: Format::Svg }).unwrap();
        let svg = std::fs::read_to_string(&path).unwrap();
        assert!(svg.contains("Fit test strip") && svg.contains("Birch ply fit test"));
        assert!(svg.contains("adjusted for a 0 mm kerf"), "the strip is cut as drawn");
        assert_eq!(svg.matches("<path").count(), 9 + 13 + 2);
        std::fs::remove_file(path).unwrap();

        let mut ended = app_first_run_on("2026-10-01", &seller);
        let refusal = ended.request(Request::ExportFitTest { id: birch, path: temp("no.svg"), format: Format::Svg }).unwrap_err();
        assert_eq!(refusal, "The trial has ended. Enter a license to export");
    }

    #[test]
    fn parts_are_laid_out_on_the_smaller_of_the_sheet_and_the_laser_bed() {
        let seller = crate::license::testing::Seller::new();
        let mut app = app_first_run_on("2026-12-01", &seller);
        // A 200 × 120 × 60 box in the starting 600 × 400 sheet: five parts on one sheet.
        app.request(Request::AddBox { a: [0.0, 0.0], b: [200.0, 120.0], height: 60.0, floor: Default::default(), raised: 0.0 }).unwrap();
        let s = app.request(Request::EndStroke).unwrap();
        assert_eq!(s.bed, None);
        assert_eq!((s.design.flat.sheets.len(), s.design.flat.sheets[0].bed_limited), (1, false));
        let undo = s.design.undo.clone();

        // A 300 × 200 bed reaches that much of each sheet, so the parts spread over more of them.
        let s = app.request(Request::SetBed { width: 300.0, length: 200.0 }).unwrap();
        assert_eq!(s.bed, Some(SheetSize { width: 300.0, length: 200.0 }));
        let sheets = &s.design.flat.sheets;
        assert!(sheets.len() > 1);
        assert!(sheets.iter().all(|sheet| (sheet.width, sheet.length, sheet.bed_limited) == (300.0, 200.0, true)));
        assert!(sheets.iter().all(|sheet| sheet.stock == SheetSize { width: 600.0, length: 400.0 }));
        assert_eq!(sheets.iter().map(|sheet| sheet.parts.len()).sum::<usize>(), 5);
        for part in sheets.iter().flat_map(|sheet| &sheet.parts) {
            assert!(!part.oversized);
            assert!(part.cuts.iter().flatten().all(|p| p[0] <= 300.0 && p[1] <= 200.0), "{} stays on the bed", part.name);
        }
        assert!(s.design.flat.warnings.is_empty());
        // The bed belongs to the machine: setting it is not a change to the design.
        assert_eq!((s.design.undo.clone(), s.design.modified), (undo, true));

        // What is exported is what the bed reaches.
        let path = temp("bed.svg");
        app.request(export_to(&path)).unwrap();
        let first = std::fs::read_to_string(path.with_file_name("bed-1.svg")).unwrap();
        assert!(first.contains("width=\"300mm\"") && first.contains("height=\"200mm\""), "{}", &first[..200]);
        for n in 1..=sheets.len() {
            std::fs::remove_file(path.with_file_name(format!("bed-{n}.svg"))).unwrap();
        }

        // A part too big for the bed is named, and never cut down to fit.
        let s = app.request(Request::SetBed { width: 150.0, length: 150.0 }).unwrap();
        assert!(s.design.flat.sheets.iter().flat_map(|sheet| &sheet.parts).any(|part| part.oversized));
        assert!(
            s.design.flat.warnings.contains(&"Floor is larger than the 150 × 150 mm the laser's bed reaches on a sheet of Birch ply".to_owned()),
            "{:?}",
            s.design.flat.warnings
        );

        // A new design is laid out for the same laser; a bad size is refused and changes nothing.
        app.request(Request::SetBed { width: 300.0, length: 200.0 }).unwrap();
        app.request(Request::New).unwrap();
        app.request(Request::AddPanel { a: [0.0, 0.0], b: [100.0, 80.0], plane: Plane::ground() }).unwrap();
        let s = app.request(Request::EndStroke).unwrap();
        assert_eq!((s.design.flat.sheets[0].width, s.design.flat.sheets[0].bed_limited), (300.0, true));
        assert_eq!(
            app.request(Request::SetBed { width: -1.0, length: 200.0 }).unwrap_err(),
            "Bed width must be more than 0 and at most 10000 mm"
        );
        let s = app.request(Request::ClearBed).unwrap();
        assert_eq!((s.bed, s.design.flat.sheets[0].width, s.design.flat.sheets[0].bed_limited), (None, 600.0, false));
        assert_eq!(serde_json::to_value(&s).unwrap()["bed"], serde_json::Value::Null);
    }

    #[test]
    fn export_stops_when_a_part_is_too_big_and_says_what_to_do() {
        let mut h = new_design();
        h.add_panel([0.0, 0.0], [700.0, 100.0]).unwrap();
        h.end_stroke();
        h.add_panel([0.0, 200.0], [50.0, 250.0]).unwrap();
        h.end_stroke();
        let path = temp("too-big.svg");
        let refused = h.request(export_to(&path)).unwrap_err();
        assert_eq!(
            refused,
            "Nothing was exported: Panel 1 is larger than the 600 × 400 mm sheet of Birch ply. \
             Make the part smaller, or set a larger sheet size in the material card"
        );
        assert!(!path.exists() && !path.with_file_name("too-big-1.svg").exists(), "not even the parts that fit");

        // The laser's bed is named when it is what limits the area.
        h.set_bed(Some(SheetSize { width: 300.0, length: 40.0 }));
        assert_eq!(
            h.request(export_to(&path)).unwrap_err(),
            "Nothing was exported: Panel 1 and Panel 2 are larger than the 300 × 40 mm the laser's bed reaches. \
             Make the part smaller, or set a larger laser bed in the material card"
        );

        // With room made for it, the same design exports.
        h.set_bed(None);
        let material = h.document().materials[0].id;
        h.set_material_sheet(material, 800.0, 400.0).unwrap();
        h.request(export_to(&path)).unwrap();
        std::fs::remove_file(path).unwrap();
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

    /// A floor with these corners, drawn by hand, and the ids of its edges.
    fn floor_with_corners(h: &mut History, corners: &[[f64; 2]]) -> (PanelId, Vec<EntityId>) {
        use crate::model::{Entity, Shape};
        let sketch = SketchId(h.allocate_id());
        let entities: Vec<Entity> = (0..corners.len()).map(|i| Entity { id: EntityId(h.allocate_id()), shape: Shape::Line { from: corners[i], to: corners[(i + 1) % corners.len()] } }).collect();
        let edges = entities.iter().map(|e| e.id).collect();
        let material = h.document().materials[0].id;
        let floor = Panel { id: PanelId(h.allocate_id()), name: "Floor".into(), sketch, material, thickness_side: ThicknessSide::Positive };
        let id = floor.id;
        let outline = Sketch { id: sketch, name: "Floor outline".into(), plane: Plane::ground(), entities };
        h.apply("Draw floor", Edit::Group(vec![Edit::add(Item::Sketch(outline)), Edit::add(Item::Panel(floor))])).unwrap();
        (id, edges)
    }

    /// Where a panel's outline is seen from above, on each of its two faces.
    /// A view's origin is on the face its thickness grows from, along its normal.
    fn from_above(view: &crate::PanelView) -> Vec<[f64; 2]> {
        view.outline.iter().flat_map(|p| [0.0, view.thickness].map(|d| [0, 1].map(|k| view.origin[k] + view.x_axis[k] * p[0] + view.y_axis[k] * p[1] + view.normal[k] * d))).collect()
    }

    /// How many panels fill a point in space, going by their outlines with the joints cut.
    fn panels_filling(scene: &crate::Scene, point: [f64; 3]) -> usize {
        let inside = |polygon: &[[f64; 2]], p: [f64; 2]| {
            let mut within = false;
            for i in 0..polygon.len() {
                let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
                if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                    within = !within;
                }
            }
            within
        };
        scene
            .panels
            .iter()
            .filter(|view| {
                let d = [0, 1, 2].map(|k| point[k] - view.origin[k]);
                let dot = |axis: [f64; 3]| d[0] * axis[0] + d[1] * axis[1] + d[2] * axis[2];
                let at = [dot(view.x_axis), dot(view.y_axis)];
                dot(view.normal) > 0.0 && dot(view.normal) < view.thickness && inside(&view.outline, at) && !view.holes.iter().any(|hole| inside(hole, at))
            })
            .count()
    }

    #[test]
    fn walls_stand_on_every_edge_of_a_six_sided_floor_and_make_a_box_of_outside_sizes() {
        let h = crate::sample::polygon_box(6, PolygonSize::Radius(60.0), 50.0, 3.0, 0.0, 0.0).unwrap();
        let scene = h.snapshot().scene;
        assert_eq!(scene.panels.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Floor", "Wall 1", "Wall 2", "Wall 3", "Wall 4", "Wall 5", "Wall 6"]);
        assert_eq!(h.document().attachments.len(), 6);
        // Six walls on the floor and six corners between them, all with fingers.
        assert_eq!(scene.joints.len(), 12);
        assert!(scene.joints.iter().all(|j| j.kind == crate::joints::Made::Finger && j.problem.is_none()), "{:#?}", scene.joints);
        assert_eq!(scene.joints.iter().filter(|j| (j.angle - 120.0).abs() < 1e-9).count(), 6);
        // The floor's corners are 60 mm from its centre, so each edge is 60 mm long.
        // It is drawn with its lowest and leftmost reach at the origin.
        let floor = &scene.panels[0];
        let inside_the_floor = |p: [f64; 2]| {
            // Inside every edge line of the floor as drawn, by a hair's allowance.
            let corners: Vec<[f64; 2]> = (0..6).map(|k| { let a = (60.0 * f64::from(k) - 120.0f64).to_radians(); [60.0 + 60.0 * a.cos(), 30.0 * 3f64.sqrt() + 60.0 * a.sin()] }).collect();
            (0..6).all(|i| { let (a, b) = (corners[i], corners[(i + 1) % 6]); (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]) >= -1e-9 })
        };
        assert!(floor.outline.iter().all(|p| inside_the_floor(*p)), "the floor's notches go inward");
        for wall in &scene.panels[1..] {
            // Outside sizes: no part of any wall, fingers included, is outside the floor's outline.
            assert!(from_above(wall).into_iter().all(inside_the_floor), "{} is outside the floor", wall.name);
            // Each stands on the floor and reaches the box height of 50 mm.
            assert_eq!(wall.origin[2], 0.0);
            let heights: Vec<f64> = wall.outline.iter().map(|p| p[1]).collect();
            assert_eq!(heights.iter().copied().fold(f64::INFINITY, f64::min), 0.0, "its tabs go down through the floor to the ground");
            assert_eq!(heights.iter().copied().fold(f64::NEG_INFINITY, f64::max), 50.0);
            // Drawn from where its inside face meets its neighbour's at each end:
            // 60 mm less 3 × tan 30° at each end.
            assert!((wall.size[0] - (60.0 - 2.0 * 3.0 * 30f64.to_radians().tan())).abs() < 1e-9 && wall.size[1] == 47.0, "{:?}", wall.size);
            assert_eq!(wall.stands_on.map(|on| on.panel), Some(floor.id));
        }
        // The walls are all cut alike.
        let first = &scene.panels[1].outline;
        for wall in &scene.panels[2..] {
            assert_eq!(wall.outline.len(), first.len(), "{}", wall.name);
            assert!(wall.outline.iter().zip(first).all(|(a, b)| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9), "{}", wall.name);
        }
    }

    #[test]
    fn boxes_of_three_to_twelve_sides_are_jointed_all_round_and_nothing_overlaps() {
        for sides in 3..=12u32 {
            for thickness in [1.5, 3.0, 6.0] {
                let radius = 80.0;
                let h = crate::sample::polygon_box(sides, PolygonSize::Radius(radius), 60.0, thickness, 0.0, 0.0).unwrap();
                let scene = h.snapshot().scene;
                let what = format!("{sides} sides in {thickness} mm");
                assert_eq!(scene.joints.len(), 2 * sides as usize, "{what}");
                assert!(scene.joints.iter().all(|j| j.kind == crate::joints::Made::Finger && j.problem.is_none()), "{what}: {:#?}", scene.joints.iter().filter(|j| j.problem.is_some()).collect::<Vec<_>>());
                // No point in space is in two panels. Sampled round the rim, where everything meets.
                let (mut twice, mut once) = (0, 0);
                for step in 0..1440 {
                    let turn = (f64::from(step) * 0.25 + 0.07).to_radians();
                    let mut reach = radius - 3.5 * thickness;
                    while reach < radius + 0.5 {
                        for z in [0.37, thickness * 0.5, thickness - 0.11, thickness + 0.4, 7.3, 21.9, 44.1, 59.3] {
                            match panels_filling(&scene, [radius + reach * turn.cos(), radius + reach * turn.sin(), z]) {
                                0 => {}
                                1 => once += 1,
                                _ => twice += 1,
                            }
                        }
                        reach += thickness * 0.19;
                    }
                }
                assert!(once > 1000 && twice == 0, "{what}: {twice} points are in two panels, {once} in one");
            }
        }
    }

    #[test]
    fn walls_on_a_floor_of_any_outline_follow_it_and_keep_the_box_height() {
        let mut h = crate::sample::polygon_box(6, PolygonSize::Radius(60.0), 50.0, 3.0, 0.0, 0.0).unwrap();
        let floor = h.document().panels[0].id;
        let before = named(&h, "Wall 3");
        // The floor leads: moved, it carries its walls.
        h.move_panel(floor, [25.0, -10.0, 0.0], false).unwrap();
        let after = named(&h, "Wall 3");
        assert!((after.origin[0] - before.origin[0] - 25.0).abs() < 1e-9 && (after.origin[1] - before.origin[1] + 10.0).abs() < 1e-9);
        assert_eq!(after.size, before.size);
        // A thicker floor takes its extra thickness out of the walls: the box stays 50 mm high.
        let thicker = h.add_material(&crate::library::LibraryEntry { name: "Thick ply".into(), thickness: 9.0, ..crate::library::LibraryEntry::of(&h.document().materials[0]) }).unwrap();
        h.set_panels_material(&[floor], thicker).unwrap();
        let wall = named(&h, "Wall 3");
        assert_eq!(wall.size[1], 41.0);
        assert_eq!(wall.outline.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max), 50.0);
        assert!(h.snapshot().scene.joints.iter().all(|j| j.kind == crate::joints::Made::Finger), "{:#?}", h.snapshot().scene.joints);
        h.undo();
        assert_eq!(named(&h, "Wall 3").size[1], 47.0);
        // One wall cut from thicker stock: its neighbours stop further from the corners they share with it.
        let third = named(&h, "Wall 3").id;
        h.set_panels_material(&[third], thicker).unwrap();
        let short = 60.0 - 3.0 * 30f64.to_radians().tan() - (9.0 + 3.0 * 120f64.to_radians().cos()) / 120f64.to_radians().sin();
        assert!((named(&h, "Wall 2").size[0] - short).abs() < 1e-9 && (named(&h, "Wall 4").size[0] - short).abs() < 1e-9, "{:?}", named(&h, "Wall 2").size);
        assert!((named(&h, "Wall 5").size[0] - before.size[0]).abs() < 1e-9);
        // Deleting a wall lets its neighbours run to the corners it shared with them.
        h.delete_panel(third).unwrap();
        assert!((named(&h, "Wall 2").size[0] - (60.0 - 3.0 * 30f64.to_radians().tan())).abs() < 1e-9, "{:?}", named(&h, "Wall 2").size);
        assert_eq!(h.document().attachments.len(), 5);
    }

    #[test]
    fn a_wall_on_a_floor_that_is_not_a_rectangle_can_only_change_height() {
        let mut h = crate::sample::polygon_box(6, PolygonSize::Radius(60.0), 50.0, 3.0, 0.0, 0.0).unwrap();
        let wall = named(&h, "Wall 2");
        let saved = h.document().clone();
        // Pulled sideways, or by an end or its foot, it is refused and says why.
        let refusal = "Wall 2 stands on a floor that is not a rectangle, so it cannot be pulled in or out or made longer. Its top edge can still be pulled to change its height";
        assert_eq!(h.move_panel(wall.id, [10.0, 0.0, 0.0], false).unwrap_err().to_string(), refusal);
        let edge = |from_y: f64, to_y: f64| wall.edges.iter().find(|e| e.from[1] == from_y && e.to[1] == to_y).unwrap().id;
        let (foot, end, top) = (edge(3.0, 3.0), edge(3.0, 50.0), edge(50.0, 50.0));
        assert_eq!(h.move_panel_edge(wall.id, end, [70.0, 20.0], false).unwrap_err().to_string(), refusal);
        assert_eq!(h.move_panel_edge(wall.id, foot, [30.0, 10.0], false).unwrap_err().to_string(), refusal);
        assert_eq!(h.document(), &saved);
        // Its top edge changes its height, and only its own.
        h.move_panel_edge(wall.id, top, [30.0, 70.0], false).unwrap();
        assert_eq!(named(&h, "Wall 2").size[1], 67.0);
        assert_eq!(named(&h, "Wall 3").size[1], 47.0);
        // All the walls can be given a box height together, as on any floor.
        let walls: Vec<PanelId> = h.document().panels[1..].iter().map(|p| p.id).collect();
        h.set_walls_height(&walls, 30.0, false).unwrap();
        assert!(walls.iter().all(|&id| h.snapshot().scene.panels.iter().find(|p| p.id == id).unwrap().size[1] == 27.0));
    }

    #[test]
    fn a_divider_is_refused_against_a_turned_wall_and_stands_between_squared_up_ones() {
        let mut h = crate::sample::polygon_box(6, PolygonSize::Radius(60.0), 50.0, 3.0, 0.0, 0.0).unwrap();
        // Wall 1 runs along the front edge and wall 4 along the back: both squared up. Wall 2 is turned.
        let (front, turned) = (named(&h, "Wall 1"), named(&h, "Wall 2"));
        assert_eq!(h.add_divider(turned.id, [100.0, 20.0, 25.0]).unwrap_err().to_string(), "Wall 2 is turned to the others, and a divider can only stand against a wall that is squared up");
        let divider = h.add_divider(front.id, [60.0, 11.0, 25.0]).unwrap();
        h.end_stroke();
        let view = h.snapshot().scene.panels.into_iter().find(|p| p.id == divider).unwrap();
        assert_eq!(view.divides.map(|d| d.between), Some([front.id, named(&h, "Wall 4").id]));
    }

    #[test]
    fn walls_are_raised_only_on_straight_edges_and_run_to_a_corner_with_no_wall_beyond_it() {
        use crate::model::{Entity, Shape};
        // A floor with one rounded corner: four lines and an arc.
        let mut h = new_design();
        let sketch = SketchId(h.allocate_id());
        let shapes = [
            Shape::Line { from: [0.0, 0.0], to: [100.0, 0.0] },
            Shape::Line { from: [100.0, 0.0], to: [100.0, 60.0] },
            Shape::Arc { center: [80.0, 60.0], radius: 20.0, start_angle: 0.0, end_angle: 90.0 },
            Shape::Line { from: [80.0, 80.0], to: [0.0, 80.0] },
            Shape::Line { from: [0.0, 80.0], to: [0.0, 0.0] },
        ];
        let entities: Vec<Entity> = shapes.into_iter().map(|shape| Entity { id: EntityId(h.allocate_id()), shape }).collect();
        let ids: Vec<EntityId> = entities.iter().map(|e| e.id).collect();
        let material = h.document().materials[0].id;
        let floor = Panel { id: PanelId(h.allocate_id()), name: "Floor".into(), sketch, material, thickness_side: ThicknessSide::Positive };
        let floor_id = floor.id;
        h.apply("Draw floor", Edit::Group(vec![Edit::add(Item::Sketch(Sketch { id: sketch, name: "Floor outline".into(), plane: Plane::ground(), entities })), Edit::add(Item::Panel(floor))])).unwrap();
        assert_eq!(h.add_walls(floor_id, &[ids[2]], 40.0).unwrap_err().to_string(), "A wall can only stand on a straight edge");
        // A wall on the right edge alone runs the edge's whole length: from the
        // square corner, where no wall stands beyond it, to where the curve starts.
        h.add_walls(floor_id, &[ids[1]], 40.0).unwrap();
        h.end_stroke();
        assert_eq!(named(&h, "Wall 1").size, [60.0, 37.0]);
        // With a wall on the front edge too, the two share the corner: each stops 3 mm short of it.
        h.add_walls(floor_id, &[ids[0]], 40.0).unwrap();
        h.end_stroke();
        assert_eq!(named(&h, "Wall 1").size, [57.0, 37.0]);
        assert_eq!(named(&h, "Wall 2").size, [97.0, 37.0]);
        let joints = h.snapshot().scene.joints;
        assert_eq!(joints.len(), 3);
        assert!(joints.iter().all(|j| j.kind == crate::joints::Made::Finger && j.problem.is_none()), "{joints:#?}");
    }

    #[test]
    fn walls_round_an_l_shaped_floor_share_its_outward_corners_and_touch_at_its_inside_one() {
        let mut h = new_design();
        let (floor, edges) = floor_with_corners(&mut h, &[[0.0, 0.0], [120.0, 0.0], [120.0, 60.0], [60.0, 60.0], [60.0, 100.0], [0.0, 100.0]]);
        h.add_walls(floor, &edges, 40.0).unwrap();
        h.end_stroke();
        // Every wall stops 3 mm short of each outward corner, and runs right to the inside corner.
        let lengths: Vec<f64> = (1..=6).map(|k| named(&h, &format!("Wall {k}")).size[0]).collect();
        assert_eq!(lengths, [114.0, 54.0, 57.0, 37.0, 54.0, 94.0]);
        let scene = h.snapshot().scene;
        // Six walls on the floor and six corners between walls, all with fingers:
        // at the inside corner too, where the two walls' fingers share the
        // square of floor just past the corner.
        assert_eq!(scene.joints.len(), 12);
        assert!(scene.joints.iter().all(|j| j.kind == crate::joints::Made::Finger && j.problem.is_none() && j.angle == 90.0), "{:#?}", scene.joints);
        assert!(scene.joints.iter().any(|j| j.names == ["Wall 3", "Wall 4"]));
        // Nothing is in two panels anywhere, and no wall hangs over the floor's edge.
        let floor_drawn = [[0.0, 0.0], [120.0, 0.0], [120.0, 60.0], [60.0, 60.0], [60.0, 100.0], [0.0, 100.0]];
        let on_the_floor = |p: [f64; 2]| (p[0] >= -1e-9 && p[1] >= -1e-9) && ((p[0] <= 120.0 + 1e-9 && p[1] <= 60.0 + 1e-9) || (p[0] <= 60.0 + 1e-9 && p[1] <= 100.0 + 1e-9));
        assert!(scene.panels[1..].iter().all(|wall| from_above(wall).into_iter().all(on_the_floor)));
        let (mut x, mut twice, mut once) = (-2.03, 0, 0);
        while x < 122.0 {
            let mut y = -2.07;
            while y < 102.0 {
                for z in [0.4, 1.5, 2.8, 3.3, 9.1, 22.7, 39.6] {
                    match panels_filling(&scene, [x, y, z]) {
                        0 => {}
                        1 => once += 1,
                        _ => twice += 1,
                    }
                }
                y += 0.61;
            }
            x += 0.59;
        }
        assert!(once > 10_000 && twice == 0, "{twice} points are in two panels");
        let _ = floor_drawn;
        // Undo takes the walls and their hold on the floor away together.
        h.undo();
        assert_eq!((h.document().panels.len(), h.document().attachments.len()), (1, 0));
    }

    #[test]
    fn a_polygon_box_is_drawn_resized_and_moved_by_its_floor_as_one_undo_step() {
        let mut h = new_design();
        let ids = h.add_polygon_box([100.0, 80.0], 6, PolygonSize::SideLength(60.0), 20.0).unwrap();
        assert_eq!(ids.len(), 7);
        // Dragged larger and taller while it is being drawn: all one undo step.
        for (side, height) in [(70.0, 30.0), (80.0, 45.0), (90.0, 50.0)] {
            h.set_polygon_box(ids[0], None, Some(PolygonSize::SideLength(side)), Some(height), true).unwrap();
        }
        h.end_stroke();
        let floor = named(&h, "Floor");
        let polygon = floor.polygon.unwrap();
        assert_eq!(polygon.sides, 6);
        assert!((polygon.side_length - 90.0).abs() < 1e-9 && (polygon.box_width - 180.0).abs() < 1e-9 && (polygon.box_length - 90.0 * 3f64.sqrt()).abs() < 1e-9);
        assert!((polygon.center[0] - 100.0).abs() < 1e-9 && (polygon.center[1] - 80.0).abs() < 1e-9);
        // The walls followed: each is the new edge less its two corners, and reaches the box height.
        let scene = h.snapshot().scene;
        for wall in &scene.panels[1..] {
            assert!((wall.size[0] - (90.0 - 2.0 * 3.0 * 30f64.to_radians().tan())).abs() < 1e-9 && wall.size[1] == 47.0, "{} {:?}", wall.name, wall.size);
        }
        assert_eq!(scene.joints.len(), 12);
        assert!(scene.joints.iter().all(|j| j.kind == crate::joints::Made::Finger && j.problem.is_none()));
        // Each edge of the floor kept its id through every resize, so each wall is still on its own edge.
        let edges: Vec<EntityId> = floor.edges.iter().map(|e| e.id).collect();
        assert_eq!(scene.panels[1..].iter().map(|w| w.stands_on.unwrap().edge).collect::<Vec<_>>(), edges);
        h.undo();
        assert!(h.document().panels.is_empty());
        h.redo();
        assert_eq!(h.document().panels.len(), 7);

        // Afterwards, typing its width resizes it about its centre, and its box length gives the same answer back.
        h.set_polygon_box(ids[0], None, Some(PolygonSize::BoxWidth(120.0)), None, false).unwrap();
        let polygon = named(&h, "Floor").polygon.unwrap();
        assert!((polygon.side_length - 60.0).abs() < 1e-9 && (polygon.center[0] - 100.0).abs() < 1e-9);
        h.set_polygon_box(ids[0], None, Some(PolygonSize::BoxLength(polygon.box_length)), None, false).unwrap();
        assert!((named(&h, "Floor").polygon.unwrap().side_length - 60.0).abs() < 1e-9);
        assert_eq!(named(&h, "Wall 1").size[1], 47.0, "its height was left alone");
        // A box height alone changes only the walls.
        h.set_polygon_box(ids[0], None, None, Some(30.0), false).unwrap();
        assert!(h.snapshot().scene.panels[1..].iter().all(|w| w.size[1] == 27.0));
        // Moving the floor, or giving the box a new centre, carries everything.
        h.set_polygon_box(ids[0], Some([0.0, 0.0]), None, None, false).unwrap();
        let polygon = named(&h, "Floor").polygon.unwrap();
        assert!(polygon.center[0].abs() < 1e-9 && polygon.center[1].abs() < 1e-9);
        h.move_panel(ids[0], [15.0, 5.0, 0.0], false).unwrap();
        let polygon = named(&h, "Floor").polygon.unwrap();
        assert!((polygon.center[0] - 15.0).abs() < 1e-9 && (polygon.center[1] - 5.0).abs() < 1e-9 && (polygon.side_length - 60.0).abs() < 1e-9);
        h.set_polygon_box(ids[0], None, Some(PolygonSize::SideLength(75.0)), None, false).unwrap();
        let polygon = named(&h, "Floor").polygon.unwrap();
        assert!((polygon.center[0] - 15.0).abs() < 1e-9 && (polygon.side_length - 75.0).abs() < 1e-9, "resized where it was moved to");
        assert!(h.snapshot().scene.joints.iter().all(|j| j.kind == crate::joints::Made::Finger));
    }

    #[test]
    fn a_polygon_box_is_refused_where_it_cannot_be_made_and_nothing_is_left_behind() {
        let mut h = new_design();
        let refused = |h: &mut History, sides: u32, size: PolygonSize, height: f64| h.add_polygon_box([0.0, 0.0], sides, size, height).unwrap_err().to_string();
        assert_eq!(refused(&mut h, 2, PolygonSize::SideLength(60.0), 40.0), "A polygon box has from 3 to 12 sides");
        assert_eq!(refused(&mut h, 13, PolygonSize::SideLength(60.0), 40.0), "A polygon box has from 3 to 12 sides");
        assert_eq!(refused(&mut h, 6, PolygonSize::SideLength(-5.0), 40.0), "A polygon box's size must be greater than zero");
        assert_eq!(refused(&mut h, 6, PolygonSize::SideLength(60.0), 3.0), "Box height must be more than the material thickness");
        // Sides shorter than the corners the walls share leave no wall at all.
        assert_eq!(refused(&mut h, 6, PolygonSize::SideLength(3.0), 40.0), "The floor would be too small for its walls");
        assert!(h.document().panels.is_empty() && h.document().sketches.is_empty() && h.document().attachments.is_empty());
        // The same refusals when resizing, and the box stays as it was.
        let ids = h.add_polygon_box([0.0, 0.0], 5, PolygonSize::BoxWidth(100.0), 40.0).unwrap();
        h.end_stroke();
        let saved = h.document().clone();
        assert_eq!(h.set_polygon_box(ids[0], None, Some(PolygonSize::SideLength(2.0)), None, false).unwrap_err().to_string(), "The floor would be too small for its walls");
        assert_eq!(h.set_polygon_box(ids[0], None, None, Some(1.0), false).unwrap_err().to_string(), "Box height must be more than the material thickness");
        assert_eq!(h.set_polygon_box(ids[1], None, Some(PolygonSize::SideLength(50.0)), None, false).unwrap_err().to_string(), "That floor is not a polygon with equal sides and one side along the front, so it cannot be resized this way");
        assert_eq!(h.document(), &saved);
        // A five-sided box 100 mm wide: a second one is named apart from the first.
        let more = h.add_polygon_box([300.0, 0.0], 3, PolygonSize::SideLength(90.0), 40.0).unwrap();
        h.end_stroke();
        let names: Vec<String> = more.iter().map(|&id| h.document().panel(id).unwrap().name.clone()).collect();
        assert_eq!(names, ["Floor 2", "Wall 6", "Wall 7", "Wall 8"]);
    }

    #[test]
    fn a_four_sided_polygon_box_is_an_ordinary_box() {
        let mut h = new_design();
        let ids = h.add_polygon_box([50.0, 50.0], 4, PolygonSize::SideLength(100.0), 40.0).unwrap();
        h.end_stroke();
        let scene = h.snapshot().scene;
        // Its floor is a rectangle, so its walls keep the rectangle's rule: two run the full width and two fit between.
        assert!(scene.panels[0].rectangular && scene.panels[0].polygon.is_some_and(|p| p.sides == 4));
        let mut lengths: Vec<f64> = scene.panels[1..].iter().map(|w| w.size[0]).collect();
        lengths.sort_by(f64::total_cmp);
        assert_eq!(lengths, [94.0, 94.0, 100.0, 100.0]);
        assert_eq!(scene.joints.len(), 8);
        assert!(scene.joints.iter().all(|j| j.kind == crate::joints::Made::Finger && j.angle == 90.0));
        // And it can be pulled like one: moving a wall outward moves the floor's edge.
        h.move_panel(ids[1], [0.0, -20.0, 0.0], false).unwrap();
        assert_eq!(named(&h, "Floor").size, [100.0, 120.0]);
        assert!(named(&h, "Floor").polygon.is_none(), "no longer square");
    }

    #[test]
    fn a_polygon_box_can_be_asked_for_as_a_request() {
        let mut h = new_design();
        let s = h.request(serde_json::from_str(r#"{"command":"add_polygon_box","args":{"center":[0,0],"sides":8,"size":{"box_width":150},"height":60}}"#).unwrap()).unwrap();
        assert_eq!(s.scene.panels.len(), 9);
        let floor = s.scene.panels[0].id.0;
        let polygon = s.scene.panels[0].polygon.unwrap();
        assert!((polygon.box_width - 150.0).abs() < 1e-9 && (polygon.box_length - 150.0).abs() < 1e-9 && polygon.sides == 8);
        let set = format!(r#"{{"command":"set_polygon_box","args":{{"floor":{floor},"size":{{"side_length":40}},"height":35,"in_drag":true}}}}"#);
        let s = h.request(serde_json::from_str(&set).unwrap()).unwrap();
        assert!((s.scene.panels[0].polygon.unwrap().side_length - 40.0).abs() < 1e-9);
        assert_eq!(s.scene.panels[1].size[1], 32.0);
        // Only what is given changes.
        let s = h.request(serde_json::from_str(&format!(r#"{{"command":"set_polygon_box","args":{{"floor":{floor},"height":50}}}}"#)).unwrap()).unwrap();
        assert!((s.scene.panels[0].polygon.unwrap().side_length - 40.0).abs() < 1e-9 && s.scene.panels[1].size[1] == 47.0);
    }
}
