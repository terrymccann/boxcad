// Everything the interface asks of the core goes through this file. Each
// request answers with a fresh snapshot of the open design, or is refused with
// a sentence saying why.

import { invoke } from "@tauri-apps/api/core";

export type Vec2 = [number, number];
export type Vec3 = [number, number, number];
export type Units = "mm" | "in";

/** One panel as the core describes it for drawing. Lengths are millimeters. */
/** A polygon box's floor: equal sides, one along the front. All outside sizes, in millimeters. */
export interface PolygonView {
  sides: number;
  center: Vec2;
  /** How far each corner is from the centre. */
  radius: number;
  side_length: number;
  /** Its reach from left to right. */
  box_width: number;
  /** From its front side straight across to the back. */
  box_length: number;
}

/** One of the sizes that fix how big a polygon box is. Each sets the others. */
export type PolygonSize = { radius: number } | { side_length: number } | { box_width: number } | { box_length: number };

export interface PanelView {
  id: number;
  name: string;
  material: string;
  material_id: number;
  thickness: number;
  /** A point on the face the thickness grows from. */
  origin: Vec3;
  x_axis: Vec3;
  y_axis: Vec3;
  /** The direction the thickness grows in. */
  normal: Vec3;
  /** Outside edge, counter-clockwise, in the panel's own x and y. */
  outline: Vec2[];
  holes: Vec2[][];
  /** Overall width and length of the outline. */
  size: Vec2;
  /** Whether it is a plain rectangle, which can be sized by typing and by dragging edges. */
  rectangular: boolean;
  /**
   * The polygon its outline is, if it lies level and has equal sides with one
   * of them along the front: what a polygon box's floor is. Outside sizes.
   */
  polygon: PolygonView | null;
  /** Its straight edges, in the panel's own x and y. */
  edges: { id: number; from: Vec2; to: Vec2 }[];
  /** The floor edge this panel stands on and follows, if it is a wall attached to a floor. */
  stands_on: { panel: number; edge: number } | null;
  /** Where this panel stands between two others, if it is a divider held between them. */
  divides: {
    between: [number, number];
    /** 0 or 1: the world axis it faces along, X or Y. */
    across: number;
    /** How far its nearer face is from the start of its space, and how wide the space is. */
    distance: number;
    room: number;
    /** Whether it keeps its share of the space, rather than its distance, when the space changes size. */
    keeps_share: boolean;
  } | null;
  /** Why the panel cannot be drawn, if it cannot. */
  problem: string | null;
}

/** A flat plane in space: a point on it, and unit vectors for its own x and y. */
export interface Plane {
  origin: Vec3;
  x_axis: Vec3;
  y_axis: Vec3;
}

/** A place where two panels meet, and how they are joined there. */
export interface JointView {
  /** The panel whose edge ends against the other, then the other. Where they cross: the one slotted from above, then the one from below. */
  panels: [number, number];
  names: [string, string];
  meeting: "corner" | "tee" | "cross";
  /** The joint as it is made: fingers at a corner, tabs through slots at a tee, or nothing cut. */
  kind: "finger" | "tab_slot" | "half_lap" | "butt";
  /** Whether its settings were chosen by the user, or are the app's. */
  chosen: boolean;
  /** The ends of the line the panels meet along, in space. */
  line: [Vec3, Vec3];
  length: number;
  /** How many fingers, counting both panels', and how wide each is. */
  finger_count: number;
  finger_width: number;
  /** The finger width and count the user asked for, where they asked. */
  asked_width: number | null;
  asked_count: number | null;
  fit: Fit;
  /** Why the joint could not be made as asked, if it could not. */
  problem: string | null;
}

export interface Scene {
  panels: PanelView[];
  joints: JointView[];
}

export interface Material {
  id: number;
  name: string;
  thickness: number;
  kerf: number;
  sheet: { width: number; length: number };
  grain: "none" | "along_width" | "along_length";
  /** Extra room cut into the slots and notches of a snug joint, in millimeters. */
  joint_clearance: number;
  /** The same for a press fit and for a loose one. */
  press_clearance: number;
  loose_clearance: number;
}

/** How tightly a joint goes together. */
export type Fit = "press" | "snug" | "loose";

/** A rectangle, in millimeters. */
export interface Rect {
  min: Vec2;
  max: Vec2;
}

/** A material's fit test strip and key as they are cut, in millimeters with y up. */
export interface FitStrip {
  size: Vec2;
  outline: Vec2[];
  /** Each row runs from tightest, at the end with the cut-off corner, to loosest. */
  kerf_slots: Rect[];
  /** The kerf each slot of that row stands for, in millimeters. */
  kerfs: number[];
  thickness_slots: Rect[];
  key: Vec2[];
}

/** A material kept in the library on this machine: a design's material without its place in a design. */
export type LibraryEntry = Omit<Material, "id">;

/** One part as it will be cut, on its sheet. */
export interface FlatPart {
  panel: number;
  name: string;
  /** The drawn size: what the part measures once cut. */
  size: Vec2;
  /** The paths the laser follows, in millimeters from the sheet's bottom-left, y up. */
  cuts: Vec2[][];
  /** Whether the part is too big for its sheet. */
  /** Whether the part was turned a quarter turn to nest better. */
  turned: boolean;
  oversized: boolean;
}

export interface FlatSheet {
  material: string;
  thickness: number;
  kerf: number;
  /** The area the parts are laid out on: the sheet, or as much of it as the laser's bed reaches. */
  width: number;
  length: number;
  /** The size of the material's own sheets. */
  stock: { width: number; length: number };
  /** Whether the laser's bed, being smaller than the sheet, set the area. */
  bed_limited: boolean;
  parts: FlatPart[];
}

/** Where the app stands: licensed, in its trial, or past it. Dates are YYYY-MM-DD. */
export type LicenseStanding =
  | { state: "licensed"; name: string; updates_until: string }
  | { state: "trial"; days_left: number }
  | { state: "trial_ended" }
  | { state: "needs_renewal"; name: string; updates_until: string; released: string; days_left: number };

/** One way a moved panel was snapped into line with another. */
export interface Snap {
  /** 0, 1 or 2: along the world's X, Y or Z. */
  axis: number;
  alignment: "touching" | "flush" | "centered" | "inset" | "even";
  panel: number;
  name: string;
}

/** Everything the interface shows for the open design. */
export interface Snapshot {
  /** The project file's name without its extension, or "Untitled". */
  name: string;
  /** The project file's full path, if the design has ever been saved. */
  file: string | null;
  modified: boolean;
  /** What Undo and Redo would act on, if anything. */
  undo: string | null;
  redo: string | null;
  display_units: Units;
  materials: Material[];
  /** The material new panels are drawn in. */
  drawing_material: number | null;
  /** That material's fit test strip, to picture it. */
  fit_strip: FitStrip | null;
  scene: Scene;
  /** Why export would stop, if a part is too big for its sheet. */
  export_stop: string | null;
  /** The parts as they will be cut, with anything to know before cutting. */
  flat: { sheets: FlatSheet[]; warnings: string[] };
  /** What the move just asked for snapped to, if anything. */
  snaps: Snap[];
  license: LicenseStanding;
  /** The materials kept on this machine, for any design to copy. */
  library: LibraryEntry[];
  /** The area this machine's laser can cut, in millimeters, if the user has said. */
  bed: { width: number; length: number } | null;
}

/** False when the interface is open in a plain browser instead of the app. */
export const inApp = "__TAURI_INTERNALS__" in window;

/**
 * Where requests go when the interface is open in a browser: a core served by
 * `boxcad-cli serve`. This is for working on the interface; the app never uses it.
 */
const BROWSER_CORE = "http://127.0.0.1:4175/request";

/** Ask the core for something. The names and arguments are the core's `Request`. */
async function ask(command: string, args?: Record<string, unknown>): Promise<Snapshot> {
  const call = args ? { command, args } : { command };
  if (inApp) return invoke<Snapshot>("request", { call });
  const response = await fetch(BROWSER_CORE, { method: "POST", body: JSON.stringify(call) }).catch(() => {
    throw "No core to talk to. Open Box CAD itself, or run: cargo run -p boxcad-cli -- serve";
  });
  const answer = await response.json();
  if (!response.ok) throw answer;
  return answer;
}

export const api = {
  snapshot: () => ask("snapshot"),
  /** Put the open design away and start an empty one. */
  newDesign: () => ask("new"),
  /** Put the open design away and open a project file. */
  open: (path: string) => ask("open", { path }),
  /** Write the design to a project file, which becomes its file. */
  save: (path: string) => ask("save", { path }),
  /** Write the flat parts as files a laser can cut, one per sheet. */
  export: (path: string, format: "svg" | "lbrn2") => ask("export", { path, format }),
  undo: () => ask("undo"),
  redo: () => ask("redo"),
  /** Thickness and kerf in millimeters. */
  setMaterialNumbers: (id: number, thickness: number, kerf: number) =>
    ask("set_material_numbers", { id, thickness, kerf }),
  /** The size of the sheets a material comes in, in millimeters. */
  setMaterialSheet: (id: number, width: number, length: number) =>
    ask("set_material_sheet", { id, width, length }),
  /** Add a copy of a material to the design. New panels are then drawn in it. */
  addMaterial: (like: number) => ask("add_material", { like }),
  renameMaterial: (id: number, name: string) => ask("rename_material", { id, name }),
  /** Refused while a panel is cut from it. */
  deleteMaterial: (id: number) => ask("delete_material", { id }),
  /** Draw new panels in this material. */
  useMaterial: (id: number) => ask("use_material", { id }),
  /** Cut these panels from another of the design's materials, as one undo step. */
  setPanelsMaterial: (ids: number[], material: number) => ask("set_panels_material", { ids, material }),
  /** Keep a copy of a material in the library on this machine. */
  saveMaterialToLibrary: (id: number) => ask("save_material_to_library", { id }),
  /** Copy a library entry into the design. */
  addMaterialFromLibrary: (name: string) => ask("add_material_from_library", { name }),
  removeMaterialFromLibrary: (name: string) => ask("remove_material_from_library", { name }),
  /** The area this machine's laser can cut, in millimeters. Kept on this machine, for every design. */
  setBed: (width: number, length: number) => ask("set_bed", { width, length }),
  /** The laser's bed sets no limit: parts are laid out on whole sheets. */
  clearBed: () => ask("clear_bed"),
  /** The extra room cut into a material's slots and notches, in millimeters. */
  setMaterialClearance: (id: number, clearance: number) => ask("set_material_clearance", { id, clearance }),
  /**
   * Choose how two panels that meet are joined. A null finger width or count
   * leaves it to the app; a count wins over a width.
   */
  setJoint: (a: number, b: number, kind: "finger" | "butt", fingerWidth: number | null, fingerCount: number | null) =>
    ask("set_joint", { a, b, kind, finger_width: fingerWidth, finger_count: fingerCount }),
  /** Make the same choice for several joints at once, each named by its two panels. Without a fit, each keeps its own. */
  setJoints: (joints: [number, number][], kind: "finger" | "butt", fingerWidth: number | null, fingerCount: number | null, fit: Fit | null = null) =>
    ask("set_joints", { joints, kind, finger_width: fingerWidth, finger_count: fingerCount, fit }),
  /** Choose how tightly joints go together, leaving the rest about them as it is. */
  setJointsFit: (joints: [number, number][], fit: Fit) => ask("set_joints_fit", { joints, fit }),
  /** The room a material gives a press, a snug and a loose joint, in millimeters. */
  setMaterialFits: (id: number, press: number, snug: number, loose: number) => ask("set_material_fits", { id, press, snug, loose }),
  /** Write a material's fit test strip, to cut and try. */
  exportFitTest: (id: number, path: string, format: "svg" | "lbrn2") => ask("export_fit_test", { id, path, format }),
  /** Set a material's kerf and fits from the first slot of each row its key's tab went into. */
  applyFitTest: (id: number, kerfSlot: number | null, thicknessSlot: number | null) =>
    ask("apply_fit_test", { id, kerf_slot: kerfSlot, thickness_slot: thicknessSlot }),
  setDisplayUnits: (units: Units) => ask("set_display_units", { units }),
  /** Start drawing a rectangular panel between two corners, in the x and y of the plane it is drawn on. */
  addPanel: (plane: Plane, a: Vec2, b: Vec2) => ask("add_panel", { plane, a, b }),
  /**
   * Start drawing an open box: a floor and four walls. `a` and `b` are opposite
   * corners of its outside on the ground; `height` is the box height.
   */
  addBox: (a: Vec2, b: Vec2, height: number) => ask("add_box", { a, b, height }),
  /** Reshape a box while it is being drawn. `panels` are its floor and four walls, as they were made. */
  setBox: (panels: number[], a: Vec2, b: Vec2, height: number) =>
    ask("set_box", { panels, a, b, height, in_drag: true }),
  /**
   * Start drawing a polygon box: a floor of equal sides about `center`, one
   * side along the front, with a wall on every edge. `size` is any one of its
   * outside sizes. Its floor and then its walls are the newest panels.
   */
  addPolygonBox: (center: Vec2, sides: number, size: PolygonSize, height: number) =>
    ask("add_polygon_box", { center, sides, size, height }),
  /** Resize or move a polygon box by its floor, or give it a new box height. Whatever is left out stays. */
  setPolygonBox: (floor: number, change: { center?: Vec2; size?: PolygonSize; height?: number }, inDrag: boolean) =>
    ask("set_polygon_box", { floor, ...change, in_drag: inDrag }),
  /** Start drawing a floor: a rectangular panel lying on the ground. */
  addFloor: (a: Vec2, b: Vec2) => ask("add_floor", { a, b }),
  /**
   * Raise walls on edges of a floor. `height` is the box height, from the
   * floor's underside to the top of the walls. Edges that already have a wall
   * are passed over. The new walls are the newest panels.
   */
  addWalls: (floor: number, edges: number[], height: number) => ask("add_walls", { floor, edges, height }),
  /** Give walls that stand on a floor a new box height, as one moment of a drag. */
  setWallsHeight: (panels: number[], height: number) => ask("set_walls_height", { panels, height, in_drag: true }),
  /**
   * Stand a divider against an upright panel, reaching across to the panel
   * facing it, or with `far` to the farthest one, crossing any between.
   * `point` is where the first panel was pressed. The divider is the newest panel.
   */
  addDivider: (from: number, point: Vec3, far: boolean) => ask("add_divider", { from, point, far }),
  /** Slide a divider so its middle is at `at` along the axis it faces, as one moment of a drag. */
  setDividerAt: (id: number, at: number, snap: number | null) => ask("set_divider_at", { id, at, snap, in_drag: true }),
  /** Put a divider's nearer face a distance from the start of its space, and choose what it keeps. */
  setDividerPlace: (id: number, distance: number, keepShare: boolean) =>
    ask("set_divider_place", { id, distance, keep_share: keepShare }),
  /** Make a rectangular panel span two corners. `inDrag` marks one moment of a drag. */
  setPanelRect: (id: number, a: Vec2, b: Vec2, inDrag: boolean) =>
    ask("set_panel_rect", { id, a, b, in_drag: inDrag }),
  setPanelSize: (id: number, width: number, length: number) => ask("set_panel_size", { id, width, length }),
  /** Push or pull one edge of a panel to pass through a point in the panel's own x and y. */
  movePanelEdge: (id: number, edge: number, to: Vec2, inDrag: boolean) =>
    ask("move_panel_edge", { id, edge, to, in_drag: inDrag }),
  deletePanel: (id: number) => ask("delete_panel", { id }),
  /** Remove several panels as one undo step. */
  deletePanels: (ids: number[]) => ask("delete_panels", { ids }),
  renamePanel: (id: number, name: string) => ask("rename_panel", { id, name }),
  /**
   * Move several panels by the same distance, as one moment of a drag. The
   * first is the one being dragged, and the one that snaps. Panels that hold
   * on to a floor or to walls follow those instead.
   */
  movePanels: (ids: number[], by: Vec3, snap: number | null) => ask("move_panels", { ids, by, snap, in_drag: true }),
  /**
   * Move a panel by a distance along X, Y and Z, as one moment of a drag. With
   * `snap`, a reach in millimeters, a sideways move is nudged into line with
   * whatever is within that reach.
   */
  movePanel: (id: number, by: Vec3, snap: number | null) => ask("move_panel", { id, by, snap, in_drag: true }),
  /** Make a copy of a panel in the same place, ready to be dragged away. It is the newest panel. */
  copyPanel: (id: number) => ask("copy_panel", { id }),
  enterLicense: (key: string) => ask("enter_license", { key }),
  /** Forget the license key, for moving it to another computer. */
  removeLicense: () => ask("remove_license"),
  /** A drag has finished: the next one is its own undo step. */
  endStroke: () => ask("end_stroke"),
  /** A drag was abandoned: put everything back as it was before it began. */
  cancelStroke: () => ask("cancel_stroke"),
};
