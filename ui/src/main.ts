import "@fontsource-variable/inter";
import { api, inApp, type Snapshot } from "./api";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { askAboutChanges, askToMakeRoom, chooseFileForFitTest, chooseFileToExport, chooseFileToOpen, chooseFileToSave } from "./files";
import { BoxToolCard } from "./box-tool-card";
import { PolygonToolCard } from "./polygon-tool-card";
import { DividerToolCard } from "./divider-tool-card";
import { FlatCard } from "./flat-card";
import { JointCard } from "./joint-card";
import { LicenseCard, standingInBrief } from "./license-card";
import { MaterialCard } from "./material-card";
import { MoveCard } from "./move-card";
import { PanelCard } from "./panel-card";
import { PanelToolCard } from "./panel-tool-card";
import { PartsCard } from "./parts-card";
import { Pills } from "./pills";
import { Toolbar } from "./toolbar";
import { BoxTool, DividerTool, JointTool, MoveTool, PanelTool, PolygonBoxTool, PushPullTool, WallsTool, type Sits, type ToolHost } from "./tools";
import { appVersion, checkForUpdates, UpdatePill, type UpdateHost } from "./updates";
import { ViewCube } from "./viewcube";
import { WallsToolCard } from "./walls-tool-card";
import { Viewport, type ViewTool } from "./viewport";

const workspace = document.getElementById("workspace")!;
const viewport = new Viewport(document.getElementById("viewport")!);
const cube = new ViewCube(workspace, (view) => viewport.lookFrom(view));
viewport.onCameraChange((camera) => cube.update(camera));

/** The design as last shown, and what is selected in it. */
let current: Snapshot | null = null;
/** The one selected panel, if exactly one is selected: it is the one its card shows. */
let selected: number | null = null;
/** Every selected panel. */
let selection: number[] = [];
/** Whether the tool in use has a card of its own, which takes the selected panel's place. */
let toolHasCard = false;
/** Panels left out of the 3D view. This is how the design is looked at, not part of it. */
const hiddenPanels = new Set<number>();
/** The joint picked with the Joint tool, by its two panels. */
let pickedJoint: [number, number] | null = null;

// ---- Showing the design ------------------------------------------------------

/** Redraw everything from a snapshot of the design. */
function show(snapshot: Snapshot, { frame = false, focusPanel = false } = {}) {
  current = snapshot;
  boxTool.sync(snapshot);
  polygonTool.sync(snapshot);
  wallsTool.sync(snapshot);
  moveTool.sync(snapshot);
  copyTool.sync(snapshot);
  selection = selection.filter((id) => snapshot.scene.panels.some((p) => p.id === id));
  selected = selection.length === 1 ? selection[0] : null;
  for (const id of [...hiddenPanels]) {
    if (!snapshot.scene.panels.some((p) => p.id === id)) hiddenPanels.delete(id);
  }
  viewport.show(snapshot.scene, { frame });
  // The panel a move tool has hold of is outlined like a selected one.
  const held = moveTool.moving?.panel ?? copyTool.moving?.panel;
  const group = (moveTool.moving?.count ?? 1) > 1;
  viewport.select(held === undefined || group ? selection : [held]);
  pills.update(snapshot, selected, selection.length);
  partsCard.update(snapshot, selection, hiddenPanels);
  materialCard.update(snapshot);
  if (selection.length && !toolHasCard) {
    materialCard.setOpen(false);
    licenseCard.setOpen(false);
  }
  panelCard.update(snapshot, toolHasCard ? [] : selection, { focus: focusPanel });
  showJoint(snapshot);
  pills.setMaterialOpen(materialCard.open);
  flatCard.update(snapshot);
  licenseCard.update(snapshot.license);
  const problems = snapshot.scene.panels.filter((p) => p.problem).map((p) => `${p.name}: ${p.problem}`);
  notify(problems.length ? problems.join(" ") : null);
}

/** Wait for the core to make a change, then show the result. A refusal is passed on. */
async function change(request: Promise<Snapshot>) {
  show(await request);
}

/** Show the picked joint in its card and in the view, if it is still there. */
function showJoint(snapshot: Snapshot) {
  const joint = pickedJoint && snapshot.scene.joints.find((j) => j.panels[0] === pickedJoint![0] && j.panels[1] === pickedJoint![1]);
  if (!joint) pickedJoint = null;
  jointCard.update(joint || null, snapshot.display_units, snapshot.scene.joints);
  viewport.showJoints(viewport.usingTool(jointTool), pickedJoint);
}

function pickJoint(panels: [number, number] | null) {
  pickedJoint = panels;
  if (panels) {
    materialCard.setOpen(false);
    licenseCard.setOpen(false);
    pills.setMaterialOpen(false);
  }
  if (current) showJoint(current);
}

function select(panel: number | null, focusPanel = false) {
  selection = panel === null ? [] : [panel];
  if (current) show(current, { focusPanel });
}

/** Add a panel to the selection, or take it out. */
function toggleSelected(panel: number) {
  selection = selection.includes(panel) ? selection.filter((id) => id !== panel) : [...selection, panel];
  if (current) show(current);
}

/** Delete everything selected, as one step. */
async function deleteSelection() {
  if (!selection.length) return;
  await change(selection.length === 1 ? api.deletePanel(selection[0]) : api.deletePanels(selection));
}

/** Tell the user about something wrong, or clear the message with nothing. */
function notify(message: unknown) {
  const notice = document.getElementById("notice")!;
  window.clearTimeout(noticeTimer);
  notice.classList.remove("good");
  notice.textContent = message ? String(message) : "";
  notice.hidden = !message;
}

/** Tell the user something went well. The message clears itself. */
function confirmDone(message: string) {
  notify(message);
  document.getElementById("notice")!.classList.add("good");
  noticeTimer = window.setTimeout(() => notify(null), 5000);
}
let noticeTimer = 0;

// ---- Tools -------------------------------------------------------------------

const tag = document.createElement("div");
tag.className = "drag-tag";
tag.hidden = true;
const hint = document.createElement("p");
hint.className = "hint";
hint.hidden = true;
workspace.append(tag, hint);

const toolHost: ToolHost = {
  viewport,
  snapshot: () => current!,
  selection: () => selection,
  show: (snapshot) => show(snapshot),
  problem: notify,
  tag: (text, e) => {
    tag.hidden = text === null;
    if (text === null) return;
    tag.textContent = text;
    if (e) {
      const box = workspace.getBoundingClientRect();
      tag.style.left = `${e.clientX - box.left}px`;
      tag.style.top = `${e.clientY - box.top}px`;
    }
  },
  drawn: (panel) => {
    useTool(null);
    select(panel, true);
  },
};

const panelTool = new PanelTool(toolHost);
const PANEL_HINTS: Record<Sits, string> = {
  flat: "Drag on the ground to draw a panel",
  front: "Drag up from the ground to draw an upright panel",
  side: "Drag up from the ground to draw an upright panel",
};

const boxTool = new BoxTool(toolHost);
const boxHint = () =>
  boxTool.shape ? "Drag the box up or down to set its height, then press Done" : "Drag on the ground to draw a box";
boxTool.onChange = (shape) => {
  boxToolCard.update(shape, current?.display_units ?? "mm");
  if (viewport.usingTool(boxTool)) hint.textContent = boxHint();
};

const polygonTool = new PolygonBoxTool(toolHost);
const polygonHint = () =>
  polygonTool.shape
    ? "Drag the box up or down to set its height, then press Done"
    : "Press where the middle of the box goes and drag outward";
polygonTool.onChange = (shape) => {
  polygonToolCard.update(shape, polygonTool.sides, current?.display_units ?? "mm");
  if (viewport.usingTool(polygonTool)) hint.textContent = polygonHint();
};

const wallsTool = new WallsTool(toolHost);
const wallsHint = () =>
  wallsTool.height === null ? "Press a floor and drag up to raise walls" : "Type the box height, then press Done";
wallsTool.onChange = (height) => {
  wallsToolCard.update(height, current?.display_units ?? "mm");
  if (viewport.usingTool(wallsTool)) hint.textContent = wallsHint();
};

const dividerTool = new DividerTool(toolHost);

const moveTool = new MoveTool(toolHost, false);
const copyTool = new MoveTool(toolHost, true);
for (const tool of [moveTool, copyTool]) {
  tool.onChange = (moving) => {
    if (!viewport.usingTool(tool)) return;
    moveCard.update(moving, current?.display_units ?? "mm");
    viewport.select(moving && moving.count > 1 ? selection : moving ? [moving.panel] : selection);
  };
}

const jointTool = new JointTool(toolHost);
jointTool.onPick = pickJoint;

const TOOLS: Record<string, { tool: ViewTool; hint: () => string }> = {
  joint: { tool: jointTool, hint: () => "Click a joint to change it" },
  move: { tool: moveTool, hint: () => "Drag a panel to move it, or pick one and type a distance" },
  copy: { tool: copyTool, hint: () => "Drag a panel to pull a copy off it" },
  box: { tool: boxTool, hint: boxHint },
  "polygon-box": { tool: polygonTool, hint: polygonHint },
  floor: { tool: new PanelTool(toolHost, true), hint: () => "Drag on the ground to draw a floor" },
  walls: { tool: wallsTool, hint: wallsHint },
  divider: { tool: dividerTool, hint: () => "Press a wall and drag along it to place a divider" },
  panel: { tool: panelTool, hint: () => PANEL_HINTS[panelTool.sits] },
  "push-pull": { tool: new PushPullTool(toolHost), hint: () => "Drag an edge of a panel to resize it" },
};

/** Take up a tool by its id, or go back to selecting with null. */
function useTool(id: string | null) {
  const entry = id ? TOOLS[id] : undefined;
  viewport.setTool(entry?.tool ?? null);
  toolbar.setActive(entry ? id : null);
  hint.textContent = entry?.hint() ?? "";
  hint.hidden = !entry;
  // The Box and Panel tools bring their own cards. Settings cards share one
  // place, so the others are put away for them.
  const drawingPanel = entry?.tool === panelTool;
  const drawingBox = entry?.tool === boxTool;
  const drawingPolygon = entry?.tool === polygonTool;
  const moving = entry?.tool === moveTool || entry?.tool === copyTool;
  const raising = entry?.tool === wallsTool;
  const dividing = entry?.tool === dividerTool;
  toolHasCard = drawingPanel || drawingBox || drawingPolygon || moving || raising || dividing;
  if (toolHasCard) {
    // Move keeps the selection, so that several panels can be moved together.
    if (moving && current) show(current);
    else select(null);
    materialCard.setOpen(false);
    licenseCard.setOpen(false);
    pills.setMaterialOpen(false);
  }
  // The Joint tool marks every joint; putting it away lets go of the picked one.
  if (entry?.tool === jointTool) select(null);
  else pickedJoint = null;
  if (current) showJoint(current);
  panelToolCard.setOpen(drawingPanel, panelTool.sits);
  boxToolCard.update(boxTool.shape, current?.display_units ?? "mm");
  boxToolCard.setOpen(drawingBox);
  polygonToolCard.update(polygonTool.shape, polygonTool.sides, current?.display_units ?? "mm");
  polygonToolCard.setOpen(drawingPolygon);
  wallsToolCard.update(wallsTool.height, current?.display_units ?? "mm");
  wallsToolCard.setOpen(raising);
  dividerToolCard.setOpen(dividing, dividerTool.far);
  moveCard.update(null, current?.display_units ?? "mm");
  moveCard.setOpen(moving, entry?.tool === copyTool);
  // With no tool card in the way, the selected panel's card comes back.
  if (!toolHasCard && current) show(current);
}

const toolbar = new Toolbar(workspace, useTool);

// With no tool in use, a click selects the panel under it, or nothing.
// Shift adds to the selection, or takes away from it; so does the parts list's tick box.
viewport.onClick = (panel, e) => (e.shiftKey && panel !== null ? toggleSelected(panel) : select(panel));

// ---- Files -------------------------------------------------------------------

/**
 * Whether the open design may be put away. With unsaved changes the user is
 * asked: Save saves first, Discard goes ahead, Cancel keeps the design open.
 */
async function mayLeave(): Promise<boolean> {
  if (!current?.modified) return true;
  const answer = await askAboutChanges(current.name);
  if (answer !== "save") return answer === "discard";
  await files.save();
  // Backing out of the save dialog leaves the changes unsaved, so stay.
  return !current.modified;
}

/** Put the open design away for another one, starting clean. */
async function replaceDesign(request: () => Promise<Snapshot>) {
  useTool(null);
  selection = [];
  hiddenPanels.clear();
  viewport.setHidden(hiddenPanels);
  show(await request(), { frame: true });
}

const files = {
  newDesign: async () => {
    if (await mayLeave()) await replaceDesign(api.newDesign);
  },
  open: async () => {
    if (!(await mayLeave())) return;
    const path = await chooseFileToOpen();
    if (path) await replaceDesign(() => api.open(path));
  },
  save: async () => {
    if (current?.file) show(await api.save(current.file));
    else await files.saveAs();
  },
  saveAs: async () => {
    const path = current && (await chooseFileToSave(current.name));
    if (path) show(await api.save(path));
  },
  exportAs: async (format: "svg" | "lbrn2") => {
    // Past the trial, exporting leads to the license card, not to a dead end.
    if (current && !mayExport(current)) {
      openLicense();
      return;
    }
    // A part too big for its sheet stops the export before a file is asked for.
    if (current?.export_stop) {
      if (await askToMakeRoom(current.export_stop)) openMaterial();
      return;
    }
    const path = current && (await chooseFileToExport(current.name, format));
    if (!path || !current) return;
    show(await api.export(path, format));
    const sheets = current.flat.sheets.length;
    confirmDone(sheets > 1 ? `Exported ${sheets} files, one per sheet` : "Exported, ready to cut");
  },
};

/** Show the material card or put it away. Settings cards share one place, so opening it puts the others away. */
function setMaterialOpen(open: boolean) {
  if (open) {
    select(null);
    licenseCard.setOpen(false);
    panelToolCard.setOpen(false);
    boxToolCard.setOpen(false);
    polygonToolCard.setOpen(false);
    moveCard.setOpen(false);
    wallsToolCard.setOpen(false);
    dividerToolCard.setOpen(false);
    pickJoint(null);
  }
  materialCard.setOpen(open);
  pills.setMaterialOpen(materialCard.open);
}

function openMaterial() {
  setMaterialOpen(true);
}

function mayExport(snapshot: Snapshot): boolean {
  const license = snapshot.license;
  return license.state === "licensed" || (license.state !== "trial_ended" && license.days_left > 0);
}

/** Show the license card. Settings cards share one place, so the others are put away. */
function openLicense() {
  select(null);
  materialCard.setOpen(false);
  panelToolCard.setOpen(false);
  boxToolCard.setOpen(false);
  polygonToolCard.setOpen(false);
  moveCard.setOpen(false);
  wallsToolCard.setOpen(false);
  dividerToolCard.setOpen(false);
  pickJoint(null);
  licenseCard.setOpen(true);
}

/** Run a file action, telling the user if it fails. */
const file = (action: () => Promise<void>) => () => void action().catch(notify);

// Closing the window with unsaved changes asks first.
if (inApp) {
  void getCurrentWindow().onCloseRequested(async (event) => {
    if (!(await mayLeave())) event.preventDefault();
  });
}

// ---- Pills and cards ---------------------------------------------------------

const pills = new Pills(workspace, {
  newDesign: file(files.newDesign),
  open: file(files.open),
  save: file(files.save),
  saveAs: file(files.saveAs),
  openLicense,
  checkForUpdates: () => void checkForUpdates(updatePill, updateHost, true),
  versionInBrief: () => (version ? `Version ${version}` : ""),
  licenseInBrief: () => (current ? standingInBrief(current.license) : ""),
  toggleFlatParts: () => flatCard.setOpen(!flatCard.open),
  toggleParts: () => partsCard.setOpen(!partsCard.open),
  exportAs: (format) => file(() => files.exportAs(format))(),
  undo: () => void change(api.undo()),
  redo: () => void change(api.redo()),
  toggleMaterial: () => setMaterialOpen(!materialCard.open),
});
// ---- Updates -----------------------------------------------------------------

const updateHost: UpdateHost = {
  license: () => current?.license ?? null,
  say: (message, good) => (good ? confirmDone(message) : notify(message)),
};
const updatePill = new UpdatePill(workspace, updateHost);
let version: string | null = null;
void appVersion().then((v) => (version = v));
// Look once at launch, quietly. Nothing installs without a press of the button.
void checkForUpdates(updatePill, updateHost, false);
// For looking at the offer in a plain browser while working on the interface.
const preview = new URLSearchParams(location.search).get("preview-update");
if (preview && !inApp) {
  updatePill.offer({ version: "0.2.0", released: preview, install: () => new Promise(() => {}) });
}

const flatCard = new FlatCard(workspace, (open) => pills.setFlatPartsOpen(open));
const partsCard = new PartsCard(workspace, {
  select: (id) => select(id),
  toggle: toggleSelected,
  rename: (id, name) => change(api.renamePanel(id, name)),
  setHidden: (id, hidden) => {
    if (hidden) hiddenPanels.add(id);
    else hiddenPanels.delete(id);
    viewport.setHidden(hiddenPanels);
    if (current) show(current);
  },
  deleteSelected: deleteSelection,
  toggled: (open) => pills.setPartsOpen(open),
});
pills.setFlatPartsOpen(flatCard.open);
const materialCard = new MaterialCard(workspace, {
  use: (id) => change(api.useMaterial(id)),
  add: (like) => change(api.addMaterial(like)),
  rename: (id, name) => change(api.renameMaterial(id, name)),
  delete: (id) => change(api.deleteMaterial(id)),
  saveToLibrary: async (id) => {
    await change(api.saveMaterialToLibrary(id));
    confirmDone("Saved to the library");
  },
  addFromLibrary: (name) => change(api.addMaterialFromLibrary(name)),
  removeFromLibrary: (name) => change(api.removeMaterialFromLibrary(name)),
  setBed: (bed) => change(bed ? api.setBed(bed.width, bed.length) : api.clearBed()),
  setNumbers: (id, thickness, kerf) => change(api.setMaterialNumbers(id, thickness, kerf)),
  setFits: (id, press, snug, loose) => change(api.setMaterialFits(id, press, snug, loose)),
  saveFitTest: async (id, name, format) => {
    // Past the trial, anything that writes a file to cut leads to the license card.
    if (current && !mayExport(current)) {
      openLicense();
      return;
    }
    const path = await chooseFileForFitTest(name, format);
    if (!path) return;
    await change(api.exportFitTest(id, path, format));
    confirmDone("Fit test saved. Cut it with kerf offset off");
  },
  applyFitTest: async (id, kerfSlot, thicknessSlot) => {
    await change(api.applyFitTest(id, kerfSlot, thicknessSlot));
    confirmDone("Fit test applied");
  },
  setSheet: (id, width, length) => change(api.setMaterialSheet(id, width, length)),
  setUnits: (units) => change(api.setDisplayUnits(units)),
  closed: () => pills.setMaterialOpen(false),
});
const licenseCard = new LicenseCard(workspace, {
  enter: async (key) => {
    await change(api.enterLicense(key));
    confirmDone("License activated. Thank you");
  },
  remove: () => change(api.removeLicense()),
  closed: () => {},
});
const panelToolCard = new PanelToolCard(
  workspace,
  (sits) => {
    panelTool.sits = sits;
    hint.textContent = PANEL_HINTS[sits];
  },
  // Closing the card by hand puts the tool away with it.
  () => {
    if (viewport.usingTool(panelTool)) useTool(null);
  },
);
const boxToolCard = new BoxToolCard(workspace, {
  setSize: (width, length, height) => boxTool.setSize(width, length, height),
  done: () => useTool(null),
  // Closing the card by hand finishes the box and puts the tool away.
  closed: () => {
    if (viewport.usingTool(boxTool)) useTool(null);
  },
});
const polygonToolCard = new PolygonToolCard(workspace, {
  setSides: (sides) => polygonTool.setSides(sides),
  setSize: (size) => polygonTool.setSize(size),
  setHeight: (height) => polygonTool.setHeight(height),
  done: () => useTool(null),
  // Closing the card by hand finishes the box and puts the tool away.
  closed: () => {
    if (viewport.usingTool(polygonTool)) useTool(null);
  },
});
const wallsToolCard = new WallsToolCard(workspace, {
  setHeight: (height) => wallsTool.setHeight(height),
  done: () => useTool(null),
  // Closing the card by hand finishes the walls and puts the tool away.
  closed: () => {
    if (viewport.usingTool(wallsTool)) useTool(null);
  },
});
const dividerToolCard = new DividerToolCard(
  workspace,
  (far) => (dividerTool.far = far),
  // Closing the card by hand puts the tool away with it.
  () => {
    if (viewport.usingTool(dividerTool)) useTool(null);
  },
);
const moveCard = new MoveCard(workspace, {
  setBy: (by) => (viewport.usingTool(copyTool) ? copyTool : moveTool).setBy(by),
  // Closing the card by hand finishes the move and puts the tool away.
  closed: () => {
    if (viewport.usingTool(moveTool) || viewport.usingTool(copyTool)) useTool(null);
  },
});
const jointCard = new JointCard(workspace, {
  set: (a, b, kind, width, count) => change(api.setJoint(a, b, kind, width, count)),
  setMany: (joints, kind, width, count, fit) => change(api.setJoints(joints, kind, width, count, fit)),
  setFit: (a, b, fit) => change(api.setJointsFit([[a, b]], fit)),
  closed: () => {
    if (pickedJoint) pickJoint(null);
  },
});
const panelCard = new PanelCard(workspace, {
  setSize: (id, width, length) => change(api.setPanelSize(id, width, length)),
  setPolygonSize: (id, size) => change(api.setPolygonBox(id, { size }, false)),
  setDividerPlace: (id, distance, keepShare) => change(api.setDividerPlace(id, distance, keepShare)),
  setMaterial: (ids, material) => change(api.setPanelsMaterial(ids, material)),
  delete: (ids) => change(ids.length === 1 ? api.deletePanel(ids[0]) : api.deletePanels(ids)),
  closed: () => {
    if (selection.length && !toolHasCard) select(null);
  },
});

// ---- Keyboard ----------------------------------------------------------------

window.addEventListener("keydown", (e) => {
  const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement;
  const command = e.metaKey || e.ctrlKey;
  const fileAction = command && { n: files.newDesign, o: files.open, s: e.shiftKey ? files.saveAs : files.save }[e.key.toLowerCase()];
  if (fileAction) {
    e.preventDefault();
    file(fileAction)();
  } else if (command && e.key.toLowerCase() === "z") {
    // While typing, undo belongs to the text.
    if (typing) return;
    e.preventDefault();
    void change(e.shiftKey ? api.redo() : api.undo()).catch(notify);
  } else if (e.key === "Escape") {
    // Give up a drag first; then put the tool away; then clear the selection.
    if (viewport.cancelDrag()) return;
    if (!hint.hidden) useTool(null);
    else if (!typing) select(null);
  } else if ((e.key === "Delete" || e.key === "Backspace") && !typing && selection.length) {
    e.preventDefault();
    void deleteSelection().catch(notify);
  }
});

api
  .snapshot()
  .then((snapshot) => {
    show(snapshot, { frame: true });
    // Say so at the start if export is locked, so it is not a surprise later.
    if (!mayExport(snapshot)) openLicense();
  })
  .catch((error) => notify(error));
