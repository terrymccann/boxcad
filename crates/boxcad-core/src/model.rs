//! The document: plain data describing a design. It holds what the user drew
//! and chose, never the cut geometry worked out from it.

use crate::id::{AttachmentId, EntityId, JointId, MaterialId, PanelId, ParameterId, SketchId};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// How lengths are shown and typed. The stored numbers are always millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DisplayUnits {
    #[default]
    #[serde(rename = "mm")]
    Millimeters,
    #[serde(rename = "in")]
    Inches,
}

/// A sheet's cuttable size, in millimeters.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SheetSize {
    pub width: f64,
    /// The sheet's other dimension: how long it is.
    pub length: f64,
}

/// Which way the grain runs on a sheet, if it matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grain {
    #[default]
    None,
    AlongWidth,
    AlongLength,
}

/// A sheet stock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub id: MaterialId,
    pub name: String,
    /// Measured thickness, which every panel of this material takes.
    pub thickness: f64,
    /// Width of material the laser removes along a cut.
    pub kerf: f64,
    pub sheet: SheetSize,
    #[serde(default)]
    pub grain: Grain,
    /// Extra room cut into every slot and notch in this material, in
    /// millimeters, so a joint goes together as tightly or as easily as wanted.
    /// Zero cuts the two sides to the same size.
    ///
    /// This is the clearance of a snug joint, the fit every joint has unless
    /// another is chosen for it.
    #[serde(default)]
    pub joint_clearance: f64,
    /// The same for a joint chosen to be a press fit: tighter than snug.
    pub press_clearance: f64,
    /// The same for a joint chosen to be loose: easier than snug.
    pub loose_clearance: f64,
}

impl Material {
    /// The extra room cut into the slots and notches of a joint with this fit.
    pub fn clearance(&self, fit: Fit) -> f64 {
        match fit {
            Fit::Press => self.press_clearance,
            Fit::Snug => self.joint_clearance,
            Fit::Loose => self.loose_clearance,
        }
    }
}

/// The most a joint clearance may be, either way, in millimeters.
pub const MOST_CLEARANCE: f64 = 1.0;

/// How far a press fit and a loose fit start from snug, in millimeters, and
/// the step between one slot of the fit test and the next.
pub const FIT_STEP: f64 = 0.05;

/// The press and loose clearances that go with a snug one until the user
/// types their own: one step either side, kept within what is allowed.
pub fn fits_around(snug: f64) -> (f64, f64) {
    // To a tenth of a micron, so that a step added to a typed number reads as typed.
    let tidy = |room: f64| ((room * 1e4).round() / 1e4).clamp(-MOST_CLEARANCE, MOST_CLEARANCE);
    (tidy(snug - FIT_STEP), tidy(snug + FIT_STEP))
}

/// How tightly a joint goes together. Each material says how much room each
/// fit needs, from its fit test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Tapped together and staying together without glue.
    Press,
    /// Pushed together by hand with no play.
    #[default]
    Snug,
    /// Dropping together easily, for parts that come apart again.
    Loose,
}

/// A flat plane in space that a sketch is drawn on. `x_axis` and `y_axis` are
/// unit vectors at right angles; the plane's normal is `x_axis` × `y_axis`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub origin: [f64; 3],
    pub x_axis: [f64; 3],
    pub y_axis: [f64; 3],
}

impl Plane {
    /// The ground: the XY plane through the origin, with Z up as its normal.
    pub fn ground() -> Self {
        Plane { origin: [0.0; 3], x_axis: [1.0, 0.0, 0.0], y_axis: [0.0, 1.0, 0.0] }
    }

    /// An upright plane seen from the front, `y` millimeters back from the
    /// origin. Its x runs along the world's X and its y runs straight up, so
    /// it faces the front: its normal is the world's −Y.
    pub fn facing_front(y: f64) -> Self {
        Plane { origin: [0.0, y, 0.0], x_axis: [1.0, 0.0, 0.0], y_axis: [0.0, 0.0, 1.0] }
    }

    /// An upright plane seen from the side, `x` millimeters along from the
    /// origin. Its x runs along the world's Y and its y runs straight up, so
    /// its normal is the world's +X.
    pub fn facing_side(x: f64) -> Self {
        Plane { origin: [x, 0.0, 0.0], x_axis: [0.0, 1.0, 0.0], y_axis: [0.0, 0.0, 1.0] }
    }

    /// Whether the plane's numbers are real and its axes are unit length and
    /// at right angles.
    pub fn is_sound(&self) -> bool {
        const TOLERANCE: f64 = 1e-9;
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let all = self.origin.iter().chain(&self.x_axis).chain(&self.y_axis);
        all.copied().all(f64::is_finite)
            && (dot(self.x_axis, self.x_axis) - 1.0).abs() < TOLERANCE
            && (dot(self.y_axis, self.y_axis) - 1.0).abs() < TOLERANCE
            && dot(self.x_axis, self.y_axis).abs() < TOLERANCE
    }

    /// The direction the plane faces.
    pub fn normal(&self) -> [f64; 3] {
        let (a, b) = (self.x_axis, self.y_axis);
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    }
}

/// The geometry of one sketch entity, in the sketch plane's own x and y.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Shape {
    Line { from: [f64; 2], to: [f64; 2] },
    /// Runs counter-clockwise from `start_angle` to `end_angle`, in degrees.
    Arc { center: [f64; 2], radius: f64, start_angle: f64, end_angle: f64 },
    Circle { center: [f64; 2], radius: f64 },
}

/// One line, arc or circle in a sketch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub id: EntityId,
    #[serde(flatten)]
    pub shape: Shape,
}

/// 2D geometry drawn on a plane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sketch {
    pub id: SketchId,
    pub name: String,
    pub plane: Plane,
    pub entities: Vec<Entity>,
}

impl Sketch {
    /// A rectangle with one corner at `corner`, drawn as four lines
    /// counter-clockwise. `entity_ids` names the bottom, right, top and left
    /// sides in that order.
    pub fn rectangle(
        id: SketchId,
        name: impl Into<String>,
        plane: Plane,
        corner: [f64; 2],
        width: f64,
        length: f64,
        entity_ids: [EntityId; 4],
    ) -> Self {
        let [x, y] = corner;
        let points = [[x, y], [x + width, y], [x + width, y + length], [x, y + length]];
        let entities = (0..4)
            .map(|i| Entity {
                id: entity_ids[i],
                shape: Shape::Line { from: points[i], to: points[(i + 1) % 4] },
            })
            .collect();
        Sketch { id, name: name.into(), plane, entities }
    }
}

/// Which side of its sketch plane a panel's thickness grows to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThicknessSide {
    /// Along the plane's normal. On the ground this is upward.
    #[default]
    Positive,
    /// Against the plane's normal.
    Negative,
}

/// A flat part: a sketch outline, as thick as its material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    pub id: PanelId,
    pub name: String,
    pub sketch: SketchId,
    pub material: MaterialId,
    #[serde(default)]
    pub thickness_side: ThicknessSide,
}

/// How two panels are joined where they meet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JointKind {
    /// Fingers on each panel interleave along the corner.
    #[default]
    Finger,
    /// The edges meet flat, to be glued. Nothing is cut into either panel.
    Butt,
}

/// One panel's part in a joint: the panel, and the edge of its outline that
/// lies along the joint, if one does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JointEnd {
    pub panel: PanelId,
    #[serde(default)]
    pub edge: Option<EntityId>,
}

/// How the user wants two panels joined. The app works out where panels meet
/// and how to join them by default; a joint is kept here only once the user
/// has chosen something for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub id: JointId,
    pub a: JointEnd,
    pub b: JointEnd,
    #[serde(default)]
    pub kind: JointKind,
    /// The width to aim for in each finger, in millimeters. `None` leaves it
    /// to the app.
    #[serde(default)]
    pub finger_width: Option<f64>,
    /// How many fingers the joint has, counting both panels'. It wins over
    /// `finger_width`. `None` leaves it to the app.
    #[serde(default)]
    pub finger_count: Option<u32>,
    /// How tightly it goes together.
    #[serde(default)]
    pub fit: Fit,
}

impl Joint {
    /// Whether this joins the two panels, whichever way round they are given.
    pub fn joins(&self, p: PanelId, q: PanelId) -> bool {
        (self.a.panel == p && self.b.panel == q) || (self.a.panel == q && self.b.panel == p)
    }
}

/// A wall holding on to the floor it stands on. The wall stands along one edge
/// of the floor and follows it when the floor moves or changes size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub id: AttachmentId,
    /// The wall.
    pub panel: PanelId,
    /// The floor it stands on, and the edge of the floor's outline it stands along.
    pub to: PanelId,
    pub edge: EntityId,
}

/// Where a divider sits in the space it divides.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Along {
    /// Its nearer face is this many millimeters from the start of the space.
    /// It stays that far when the space changes size.
    Offset(f64),
    /// Its middle is this share of the way across the space, from 0 to 1. A
    /// half is centered. It keeps its share when the space changes size.
    Share(f64),
}

/// A divider holding on to the two walls it runs between. It reaches from
/// one to the other, stands as low as they do, and keeps its place along them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub id: AttachmentId,
    /// The divider.
    pub panel: PanelId,
    /// The two panels it runs between. They face each other.
    pub between: [PanelId; 2],
    pub at: Along,
}

/// The fewest fingers a finger joint can have: one on one panel between two on the other.
pub const FEWEST_FINGERS: u32 = 3;

/// What kind of number a parameter is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParameterUnit {
    /// Millimeters.
    #[default]
    Length,
    /// Degrees.
    Angle,
    /// A plain count or ratio.
    Number,
}

/// A named number the design can refer to, such as `width`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    pub id: ParameterId,
    pub name: String,
    pub value: f64,
    #[serde(default)]
    pub unit: ParameterUnit,
}

/// A whole design. Change it through [`crate::Edit`] so that every change can
/// be undone; the fields are public for reading.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub name: String,
    #[serde(default)]
    pub display_units: DisplayUnits,
    #[serde(default)]
    pub materials: Vec<Material>,
    #[serde(default)]
    pub sketches: Vec<Sketch>,
    #[serde(default)]
    pub panels: Vec<Panel>,
    #[serde(default)]
    pub joints: Vec<Joint>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub spans: Vec<Span>,
    #[serde(default)]
    pub parameters: Vec<Parameter>,
    /// The next unused id. It only ever goes up, so ids are never reused.
    pub next_id: u64,
}

/// A way a document can be wrong.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ModelError {
    #[error("id {0} is used more than once")]
    DuplicateId(u64),
    #[error("id {0} was never issued by this document")]
    UnissuedId(u64),
    #[error("{what} needs a name")]
    MissingName { what: &'static str },
    #[error(
        "\"{0}\" is not a usable parameter name: use letters, digits and underscores, not starting with a digit"
    )]
    BadParameterName(String),
    #[error("two parameters are both named \"{0}\"")]
    DuplicateParameterName(String),
    #[error("{what} must be {rule}")]
    BadNumber { what: String, rule: &'static str, value: f64 },
    #[error("sketch \"{0}\" has a plane whose axes are not unit length and at right angles")]
    BadPlane(String),
    #[error("panel \"{panel}\" refers to sketch {sketch}, which does not exist")]
    MissingSketch { panel: String, sketch: SketchId },
    #[error("panel \"{panel}\" refers to material {material}, which does not exist")]
    MissingMaterial { panel: String, material: MaterialId },
    #[error("a joint refers to panel {0}, which does not exist")]
    JointWithoutPanel(PanelId),
    #[error("a joint must be between two different panels")]
    JointWithItself,
    #[error("two joints are both between panels {0} and {1}")]
    DuplicateJoint(PanelId, PanelId),
    #[error("an attachment refers to panel {0}, which does not exist")]
    AttachmentWithoutPanel(PanelId),
    #[error("an attachment refers to an edge that panel {0} does not have")]
    AttachmentWithoutEdge(PanelId),
    #[error("panel {0} is attached more than once, or to itself")]
    AttachedTwice(PanelId),
    #[error("a divider's place is not a real distance, or not a share between 0 and 1")]
    BadPlace,
    #[error("Finger count must be an odd number, 3 or more")]
    BadFingerCount,
    #[error("Joint clearance must be between -{MOST_CLEARANCE} and {MOST_CLEARANCE} mm")]
    BadClearance,
}

impl Default for Document {
    fn default() -> Self {
        Document::new("Untitled")
    }
}

impl Document {
    /// An empty design.
    pub fn new(name: impl Into<String>) -> Self {
        Document {
            name: name.into(),
            display_units: DisplayUnits::default(),
            materials: Vec::new(),
            sketches: Vec::new(),
            panels: Vec::new(),
            joints: Vec::new(),
            attachments: Vec::new(),
            spans: Vec::new(),
            parameters: Vec::new(),
            next_id: 1,
        }
    }

    /// Issue an id for something about to be added. Issuing is not an edit and
    /// is not undone: an id that was handed out is never handed out again.
    pub fn allocate_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn material(&self, id: MaterialId) -> Option<&Material> {
        self.materials.iter().find(|m| m.id == id)
    }

    pub fn sketch(&self, id: SketchId) -> Option<&Sketch> {
        self.sketches.iter().find(|s| s.id == id)
    }

    pub fn panel(&self, id: PanelId) -> Option<&Panel> {
        self.panels.iter().find(|p| p.id == id)
    }

    pub fn joint(&self, id: JointId) -> Option<&Joint> {
        self.joints.iter().find(|j| j.id == id)
    }

    /// What the user has chosen for the joint between two panels, if anything.
    pub fn joint_between(&self, p: PanelId, q: PanelId) -> Option<&Joint> {
        self.joints.iter().find(|j| j.joins(p, q))
    }

    pub fn parameter(&self, id: ParameterId) -> Option<&Parameter> {
        self.parameters.iter().find(|p| p.id == id)
    }

    /// Check the whole document. Every edit is checked this way before it is
    /// kept, and so is every file that is opened.
    pub fn validate(&self) -> Result<(), ModelError> {
        let mut seen = HashSet::new();
        let mut claim = |id: u64| {
            if id == 0 || id >= self.next_id {
                Err(ModelError::UnissuedId(id))
            } else if !seen.insert(id) {
                Err(ModelError::DuplicateId(id))
            } else {
                Ok(())
            }
        };

        for m in &self.materials {
            claim(m.id.0)?;
            named(&m.name, "a material")?;
            positive(m.thickness, || "Material thickness".into())?;
            not_negative(m.kerf, || "Material kerf".into())?;
            positive(m.sheet.width, || "Sheet width".into())?;
            positive(m.sheet.length, || "Sheet length".into())?;
            for fit in [Fit::Press, Fit::Snug, Fit::Loose] {
                let clearance = m.clearance(fit);
                if !(clearance.is_finite() && clearance.abs() <= MOST_CLEARANCE) {
                    return Err(ModelError::BadClearance);
                }
            }
        }

        for s in &self.sketches {
            claim(s.id.0)?;
            named(&s.name, "a sketch")?;
            if !s.plane.is_sound() {
                return Err(ModelError::BadPlane(s.name.clone()));
            }
            for e in &s.entities {
                claim(e.id.0)?;
                check_shape(&e.shape, &s.name)?;
            }
        }

        for p in &self.panels {
            claim(p.id.0)?;
            named(&p.name, "a panel")?;
            if self.sketch(p.sketch).is_none() {
                return Err(ModelError::MissingSketch { panel: p.name.clone(), sketch: p.sketch });
            }
            if self.material(p.material).is_none() {
                return Err(ModelError::MissingMaterial {
                    panel: p.name.clone(),
                    material: p.material,
                });
            }
        }

        for (i, j) in self.joints.iter().enumerate() {
            claim(j.id.0)?;
            for end in [j.a, j.b] {
                if self.panel(end.panel).is_none() {
                    return Err(ModelError::JointWithoutPanel(end.panel));
                }
            }
            if j.a.panel == j.b.panel {
                return Err(ModelError::JointWithItself);
            }
            if self.joints[..i].iter().any(|other| other.joins(j.a.panel, j.b.panel)) {
                return Err(ModelError::DuplicateJoint(j.a.panel, j.b.panel));
            }
            if let Some(width) = j.finger_width {
                positive(width, || "Finger width".into())?;
            }
            if j.finger_count.is_some_and(|n| n < FEWEST_FINGERS || n % 2 == 0) {
                return Err(ModelError::BadFingerCount);
            }
        }

        for (i, a) in self.attachments.iter().enumerate() {
            claim(a.id.0)?;
            let wall = self.panel(a.panel).ok_or(ModelError::AttachmentWithoutPanel(a.panel))?;
            let floor = self.panel(a.to).ok_or(ModelError::AttachmentWithoutPanel(a.to))?;
            if wall.id == floor.id || self.attachments[..i].iter().any(|other| other.panel == a.panel) {
                return Err(ModelError::AttachedTwice(a.panel));
            }
            let has_edge = self.sketch(floor.sketch).is_some_and(|s| s.entities.iter().any(|e| e.id == a.edge));
            if !has_edge {
                return Err(ModelError::AttachmentWithoutEdge(a.to));
            }
        }

        for (i, span) in self.spans.iter().enumerate() {
            claim(span.id.0)?;
            for panel in [span.panel, span.between[0], span.between[1]] {
                if self.panel(panel).is_none() {
                    return Err(ModelError::AttachmentWithoutPanel(panel));
                }
            }
            let twice = self.spans[..i].iter().any(|other| other.panel == span.panel)
                || self.attachments.iter().any(|a| a.panel == span.panel)
                || span.between.contains(&span.panel)
                || span.between[0] == span.between[1];
            if twice {
                return Err(ModelError::AttachedTwice(span.panel));
            }
            let sound = match span.at {
                Along::Offset(distance) => distance.is_finite(),
                Along::Share(share) => share > 0.0 && share < 1.0,
            };
            if !sound {
                return Err(ModelError::BadPlace);
            }
        }

        let mut names = HashSet::new();
        for p in &self.parameters {
            claim(p.id.0)?;
            if !is_parameter_name(&p.name) {
                return Err(ModelError::BadParameterName(p.name.clone()));
            }
            if !names.insert(p.name.as_str()) {
                return Err(ModelError::DuplicateParameterName(p.name.clone()));
            }
            finite(p.value, || format!("Parameter \"{}\"", p.name))?;
        }
        Ok(())
    }
}

fn named(name: &str, what: &'static str) -> Result<(), ModelError> {
    if name.trim().is_empty() { Err(ModelError::MissingName { what }) } else { Ok(()) }
}

/// Parameter names will appear in expressions, so they are kept to identifiers.
fn is_parameter_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_')
}

fn finite(value: f64, what: impl Fn() -> String) -> Result<(), ModelError> {
    if value.is_finite() {
        Ok(())
    } else {
        Err(ModelError::BadNumber { what: what(), rule: "a real number", value })
    }
}

fn positive(value: f64, what: impl Fn() -> String) -> Result<(), ModelError> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(ModelError::BadNumber { what: what(), rule: "greater than zero", value })
    }
}

fn not_negative(value: f64, what: impl Fn() -> String) -> Result<(), ModelError> {
    if value.is_finite() && value >= 0.0 {
        Ok(())
    } else {
        Err(ModelError::BadNumber { what: what(), rule: "zero or more", value })
    }
}


fn check_shape(shape: &Shape, sketch: &str) -> Result<(), ModelError> {
    let what = |part: &str| format!("{part} in sketch \"{sketch}\"");
    let point = |p: &[f64; 2], part: &str| {
        finite(p[0], || what(part))?;
        finite(p[1], || what(part))
    };
    match shape {
        Shape::Line { from, to } => {
            point(from, "A line's start")?;
            point(to, "A line's end")?;
            let length = (to[0] - from[0]).hypot(to[1] - from[1]);
            positive(length, || what("A line's length"))
        }
        Shape::Arc { center, radius, start_angle, end_angle } => {
            point(center, "An arc's center")?;
            positive(*radius, || what("An arc's radius"))?;
            finite(*start_angle, || what("An arc's start angle"))?;
            finite(*end_angle, || what("An arc's end angle"))
        }
        Shape::Circle { center, radius } => {
            point(center, "A circle's center")?;
            positive(*radius, || what("A circle's radius"))
        }
    }
}
