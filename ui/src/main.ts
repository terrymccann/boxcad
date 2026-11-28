import "@fontsource-variable/inter";
import { api, type Snapshot } from "./api";
import { MaterialCard } from "./material-card";
import { PanelCard } from "./panel-card";
import { Pills } from "./pills";
import { Toolbar } from "./toolbar";
import { PanelTool, PushPullTool, type ToolHost } from "./tools";
import { ViewCube } from "./viewcube";
import { Viewport, type ViewTool } from "./viewport";

const workspace = document.getElementById("workspace")!;
const viewport = new Viewport(document.getElementById("viewport")!);
const cube = new ViewCube(workspace, (view) => viewport.lookFrom(view));
viewport.onCameraChange((camera) => cube.update(camera));

/** The design as last shown, and what is selected in it. */
let current: Snapshot | null = null;
let selected: number | null = null;

// ---- Showing the design ------------------------------------------------------

/** Redraw everything from a snapshot of the design. */
function show(snapshot: Snapshot, { frame = false, focusPanel = false } = {}) {
  current = snapshot;
  if (!snapshot.scene.panels.some((p) => p.id === selected)) selected = null;
  viewport.show(snapshot.scene, { frame });
  viewport.select(selected);
  pills.update(snapshot, selected);
  materialCard.update(snapshot);
  if (selected !== null) materialCard.setOpen(false);
  panelCard.update(snapshot, selected, { focus: focusPanel });
  pills.setMaterialOpen(materialCard.open);
  const problems = snapshot.scene.panels.filter((p) => p.problem).map((p) => `${p.name}: ${p.problem}`);
  notify(problems.length ? problems.join(" ") : null);
}

/** Wait for the core to make a change, then show the result. A refusal is passed on. */
async function change(request: Promise<Snapshot>) {
  show(await request);
}

function select(panel: number | null, focusPanel = false) {
  selected = panel;
  if (current) show(current, { focusPanel });
}

/** Tell the user about something wrong. */
function notify(message: unknown) {
  const notice = document.getElementById("notice")!;
  notice.textContent = message ? String(message) : "";
  notice.hidden = !message;
}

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

const TOOLS: Record<string, { tool: ViewTool; hint: string }> = {
  panel: { tool: new PanelTool(toolHost), hint: "Drag on the ground to draw a panel" },
  "push-pull": { tool: new PushPullTool(toolHost), hint: "Drag an edge of a panel to resize it" },
};

/** Take up a tool by its id, or go back to selecting with null. */
function useTool(id: string | null) {
  const entry = id ? TOOLS[id] : undefined;
  viewport.setTool(entry?.tool ?? null);
  toolbar.setActive(entry ? id : null);
  hint.textContent = entry?.hint ?? "";
  hint.hidden = !entry;
}

const toolbar = new Toolbar(workspace, useTool);

// With no tool in use, a click selects the panel under it, or nothing.
viewport.onClick = (panel) => select(panel);

// ---- Pills and cards ---------------------------------------------------------

const pills = new Pills(workspace, {
  undo: () => void change(api.undo()),
  redo: () => void change(api.redo()),
  toggleMaterial: () => {
    const open = !materialCard.open;
    // One settings card at a time: opening the material puts the panel away.
    if (open) select(null);
    materialCard.setOpen(open);
    pills.setMaterialOpen(materialCard.open);
  },
});
const materialCard = new MaterialCard(workspace, {
  setNumbers: (id, thickness, kerf) => change(api.setMaterialNumbers(id, thickness, kerf)),
  setUnits: (units) => change(api.setDisplayUnits(units)),
  closed: () => pills.setMaterialOpen(false),
});
const panelCard = new PanelCard(workspace, {
  setSize: (id, width, depth) => change(api.setPanelSize(id, width, depth)),
  delete: (id) => change(api.deletePanel(id)),
  closed: () => {
    if (selected !== null) select(null);
  },
});

// ---- Keyboard ----------------------------------------------------------------

window.addEventListener("keydown", (e) => {
  const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement;
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "z") {
    // While typing, undo belongs to the text.
    if (typing) return;
    e.preventDefault();
    void change(e.shiftKey ? api.redo() : api.undo()).catch(notify);
  } else if (e.key === "Escape") {
    // Give up a drag first; then put the tool away; then clear the selection.
    if (viewport.cancelDrag()) return;
    if (!hint.hidden) useTool(null);
    else if (!typing) select(null);
  } else if ((e.key === "Delete" || e.key === "Backspace") && !typing && selected !== null) {
    e.preventDefault();
    void change(api.deletePanel(selected)).catch(notify);
  }
});

api
  .snapshot()
  .then((snapshot) => show(snapshot, { frame: true }))
  .catch((error) => notify(error));
