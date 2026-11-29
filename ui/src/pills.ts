// The pills: the project name at top left, the actions at top right, and the
// size readout at bottom center.

import type { Snapshot } from "./api";
import { icon, LOGO, type IconName } from "./icons";
import { attachMenu } from "./menu";
import { formatSize } from "./units";

export interface PillActions {
  newDesign(): void;
  open(): void;
  save(): void;
  saveAs(): void;
  openLicense(): void;
  checkForUpdates(): void;
  /** The running version, for the menu. */
  versionInBrief(): string;
  /** A few words on the license or trial, for the menu. */
  licenseInBrief(): string;
  toggleFlatParts(): void;
  toggleParts(): void;
  exportAs(format: "svg" | "lbrn2"): void;
  undo(): void;
  redo(): void;
  toggleMaterial(): void;
}

export class Pills {
  private name = document.createElement("span");
  private state = document.createElement("span");
  private project = document.createElement("button");
  private undo: HTMLButtonElement;
  private redo: HTMLButtonElement;
  private flatParts: HTMLButtonElement;
  private parts: HTMLButtonElement;
  private exportButton = document.createElement("button");
  private readout = document.createElement("div");
  private material = document.createElement("button");
  private sizes = document.createElement("span");

  constructor(host: HTMLElement, actions: PillActions) {
    // The project pill is a button: it opens the menu of things to do with the file.
    const project = this.project;
    project.type = "button";
    project.className = "pill project-pill";
    this.name.className = "project-name";
    this.state.className = "project-state";
    project.innerHTML = LOGO + icon("chevron", 16);
    project.lastElementChild!.before(this.name, this.state);

    const command = navigator.platform.startsWith("Mac") ? "⌘" : "Ctrl+";
    host.appendChild(project);
    attachMenu(host, project, "file-menu", [
      { label: "New", detail: `${command}N`, run: actions.newDesign },
      { label: "Open…", detail: `${command}O`, run: actions.open },
      { label: "Save", detail: `${command}S`, run: actions.save },
      { label: "Save as…", detail: `⇧${command}S`, run: actions.saveAs },
      { label: "License…", detail: actions.licenseInBrief, run: actions.openLicense },
      { label: "Check for updates…", detail: actions.versionInBrief, run: actions.checkForUpdates },
    ]);

    const bar = document.createElement("div");
    bar.className = "pill action-pill";
    bar.setAttribute("role", "toolbar");
    bar.setAttribute("aria-label", "Actions");
    this.undo = action("Undo", "undo", actions.undo);
    this.redo = action("Redo", "redo", actions.redo);
    this.flatParts = action("Flat parts", "flatParts", actions.toggleFlatParts);
    this.flatParts.setAttribute("aria-pressed", "false");
    this.parts = action("Parts", "parts", actions.toggleParts);
    this.parts.setAttribute("aria-pressed", "false");
    const exportButton = this.exportButton;
    exportButton.type = "button";
    exportButton.className = "export";
    exportButton.innerHTML = `${icon("export", 18)}Export`;
    bar.append(
      this.undo,
      this.redo,
      this.parts,
      // These open cards that are not built yet.
      action("Parameters", "parameters"),
      this.flatParts,
      action("Search commands", "search"),
      exportButton,
    );
    host.appendChild(bar);
    attachMenu(host, exportButton, "export-menu", [
      { label: "SVG", detail: ".svg", run: () => actions.exportAs("svg") },
      { label: "LightBurn project", detail: ".lbrn2", run: () => actions.exportAs("lbrn2") },
    ]);

    this.readout.className = "pill readout-pill";
    this.material.type = "button";
    this.material.className = "readout-material";
    this.material.setAttribute("aria-expanded", "false");
    this.material.addEventListener("click", actions.toggleMaterial);
    this.readout.append(this.sizes, this.material);

    host.appendChild(this.readout);
  }

  /** `selected` is the one selected panel, if exactly one is; `count` is how many are. */
  update(snapshot: Snapshot, selected: number | null, count = selected === null ? 0 : 1) {
    this.name.textContent = snapshot.name;
    // A design with a file is Saved or Edited; one without is New or Not saved.
    this.state.textContent = snapshot.file
      ? snapshot.modified ? "Edited" : "Saved"
      : snapshot.modified ? "Not saved" : "New";
    this.project.setAttribute("aria-label", `Project: ${snapshot.name}, ${this.state.textContent}. Open the file menu`);

    // There is something to export once there is something to cut.
    this.exportButton.disabled = !snapshot.flat.sheets.length;
    this.undo.disabled = !snapshot.undo;
    this.undo.setAttribute("aria-label", snapshot.undo ? `Undo: ${snapshot.undo}` : "Undo");
    this.redo.disabled = !snapshot.redo;
    this.redo.setAttribute("aria-label", snapshot.redo ? `Redo: ${snapshot.redo}` : "Redo");

    // The selected panel's size; with nothing selected, the only panel's, or a count.
    const units = snapshot.display_units;
    const panels = snapshot.scene.panels;
    const shown = panels.find((p) => p.id === selected) ?? (panels.length === 1 ? panels[0] : null);
    if (count > 1) {
      this.sizes.replaceChildren(entry("Selected", `${count} panels`));
    } else if (shown) {
      this.sizes.replaceChildren(entry(shown.name, formatSize([shown.size[0], shown.size[1], shown.thickness], units)));
    } else {
      this.sizes.replaceChildren(...(panels.length ? [entry("Panels", String(panels.length))] : []));
    }
    this.sizes.hidden = !panels.length;
    const material = snapshot.materials.find((m) => m.id === snapshot.drawing_material) ?? snapshot.materials[0];
    this.material.hidden = !material;
    if (material) {
      this.material.innerHTML = icon("chevron", 16);
      this.material.prepend(...entry("Material", material.name).childNodes);
      this.material.setAttribute("aria-label", `Material: ${material.name}. Open material settings`);
    }
    this.readout.hidden = !material && !snapshot.scene.panels.length;
  }

  /** Show whether the parts list is open. */
  setPartsOpen(open: boolean) {
    this.parts.setAttribute("aria-pressed", String(open));
  }

  /** Show whether the flat parts card is open. */
  setFlatPartsOpen(open: boolean) {
    this.flatParts.setAttribute("aria-pressed", String(open));
  }

  /** Show whether the material card is open. */
  setMaterialOpen(open: boolean) {
    this.material.setAttribute("aria-expanded", String(open));
  }
}

function action(label: string, name: IconName, press?: () => void): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "action";
  button.setAttribute("aria-label", label);
  button.innerHTML = icon(name);
  if (press) button.addEventListener("click", press);
  else button.disabled = true;
  return button;
}

/** A dim label followed by its value, as in "Material Birch ply". */
function entry(label: string, value: string): HTMLElement {
  const item = document.createElement("span");
  item.className = "readout-entry";
  const dim = document.createElement("span");
  dim.className = "readout-label";
  dim.textContent = label;
  const strong = document.createElement("span");
  strong.className = "readout-value";
  strong.textContent = value;
  item.append(dim, " ", strong);
  return item;
}
