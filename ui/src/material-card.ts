// The material card: the design's materials, one shown at a time. For the one
// shown: its name, the sheet's measured thickness, the laser's kerf and the
// sheet's size, as exact numbers. New panels are drawn in the one shown. It
// also holds the library of materials kept on this machine, and the units
// lengths are shown in. It opens from the readout pill.

import type { LibraryEntry, Material, Snapshot, Units } from "./api";
import { CardFrame, numberField, onCommit, selectField, setChoices, textField } from "./fields";
import { icon } from "./icons";
import { formatLength, parseLength } from "./units";

export interface MaterialActions {
  /** Show this material and draw new panels in it. */
  use(id: number): Promise<void>;
  /** Add a copy of this material to the design. */
  add(like: number): Promise<void>;
  rename(id: number, name: string): Promise<void>;
  /** Rejects with the reason while a panel is cut from it. */
  delete(id: number): Promise<void>;
  /** Thickness and kerf in millimeters. Rejects with the reason if refused. */
  setNumbers(id: number, thickness: number, kerf: number): Promise<void>;
  /** The extra room cut into slots and notches, in millimeters. */
  setClearance(id: number, clearance: number): Promise<void>;
  /** Sheet width and length in millimeters. */
  setSheet(id: number, width: number, length: number): Promise<void>;
  /** Keep a copy of this material in the library on this machine. */
  saveToLibrary(id: number): Promise<void>;
  /** Copy a library entry into the design. */
  addFromLibrary(name: string): Promise<void>;
  removeFromLibrary(name: string): Promise<void>;
  setUnits(units: Units): Promise<void>;
  closed(): void;
}

export class MaterialCard {
  private frame: CardFrame;
  private picker = selectField("Material");
  private usedBy = document.createElement("p");
  private name = textField("Name");
  private thickness = numberField("Thickness");
  private kerf = numberField("Kerf");
  private clearance = numberField("Joint clearance");
  private sheetWidth = numberField("Sheet width");
  private sheetLength = numberField("Sheet length");
  private library = document.createElement("details");
  private libraryTitle = document.createElement("summary");
  private keep = document.createElement("button");
  private entries = document.createElement("ul");
  private unitButtons = new Map<Units, HTMLButtonElement>();
  private materials: Material[] = [];
  private material: Material | null = null;
  private shelf: LibraryEntry[] = [];
  private panels = 0;
  private units: Units = "mm";
  /** The library entry whose removal is waiting for a yes. */
  private removing: string | null = null;

  constructor(host: HTMLElement, private actions: MaterialActions) {
    this.frame = new CardFrame(host, "Material settings", actions.closed);
    this.frame.title.textContent = "Material";
    this.frame.root.classList.add("material-card");

    this.picker.select.setAttribute("aria-label", "Material shown, and drawn in");
    this.picker.select.addEventListener("change", () => {
      const id = Number(this.picker.select.value);
      void this.frame.run(() => this.actions.use(id));
    });
    this.usedBy.className = "card-caption";

    const unitsRow = document.createElement("div");
    unitsRow.className = "segmented";
    unitsRow.setAttribute("role", "group");
    unitsRow.setAttribute("aria-label", "Units");
    for (const [units, label] of [["mm", "Millimeters"], ["in", "Inches"]] as const) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.addEventListener("click", () => void this.frame.run(() => this.actions.setUnits(units)));
      this.unitButtons.set(units, button);
      unitsRow.appendChild(button);
    }

    onCommit(this.name.input, () => this.commitName(), () => this.fill());
    for (const field of [this.thickness, this.kerf]) {
      onCommit(field.input, () => this.commit(), () => this.fill());
    }
    onCommit(this.clearance.input, () => this.commitClearance(), () => this.fill());
    for (const field of [this.sheetWidth, this.sheetLength]) {
      onCommit(field.input, () => this.commitSheet(), () => this.fill());
    }

    const add = cardButton("Add material");
    add.title = "Add a copy of this material to the design";
    add.addEventListener("click", () => this.withMaterial((m) => this.actions.add(m.id)));
    const remove = cardButton("Delete");
    remove.classList.add("danger");
    remove.setAttribute("aria-label", "Delete this material from the design");
    remove.addEventListener("click", () => this.withMaterial((m) => this.actions.delete(m.id)));
    const pair = document.createElement("div");
    pair.className = "card-buttons";
    pair.append(add, remove);

    // The library: materials kept on this machine, for any design to copy.
    this.library.className = "library";
    const caption = document.createElement("p");
    caption.className = "card-caption";
    caption.textContent = "Materials kept on this computer. A design keeps its own copy of each one it uses.";
    this.keep.type = "button";
    this.keep.className = "card-button";
    this.keep.addEventListener("click", () => this.withMaterial((m) => this.actions.saveToLibrary(m.id)));
    this.entries.className = "library-list";
    this.library.append(this.libraryTitle, caption, this.keep, this.entries);
    this.library.addEventListener("toggle", () => this.frame.settle());

    this.frame.body.append(
      this.picker.row,
      this.usedBy,
      this.name.row,
      this.thickness.row,
      this.kerf.row,
      this.clearance.row,
      this.sheetWidth.row,
      this.sheetLength.row,
      pair,
      this.library,
      unitsRow,
    );
  }

  get open(): boolean {
    return this.frame.open;
  }

  setOpen(open: boolean) {
    if (!this.frame.setOpen(open) || !open) return;
    this.fill();
    this.thickness.input.focus();
  }

  update(snapshot: Snapshot) {
    this.materials = snapshot.materials;
    this.material = snapshot.materials.find((m) => m.id === snapshot.drawing_material) ?? snapshot.materials[0] ?? null;
    this.shelf = snapshot.library;
    this.panels = snapshot.scene.panels.filter((p) => p.material_id === this.material?.id).length;
    this.units = snapshot.display_units;
    if (!this.shelf.some((e) => e.name === this.removing)) this.removing = null;
    if (!this.material) this.setOpen(false);
    this.fill();
  }

  /** Do something with the material shown, showing the reason here if it is refused. */
  private withMaterial(act: (material: Material) => Promise<void>) {
    const material = this.material;
    if (material) void this.frame.run(() => act(material));
  }

  /** Show the design's current values, dropping anything half-typed. */
  private fill() {
    const material = this.material;
    if (!material) return;
    const choices = this.materials.map((m) => ({ value: String(m.id), label: `${m.name}, ${formatLength(m.thickness, this.units)}` }));
    setChoices(this.picker.select, choices, String(material.id));
    const users = this.panels === 1 ? "1 panel is" : `${this.panels} panels are`;
    this.usedBy.textContent = `New panels are drawn in this material. ${this.panels ? `${users} cut from it.` : "No panel is cut from it yet."}`;
    this.name.input.value = material.name;
    this.thickness.input.value = formatLength(material.thickness, this.units, false);
    this.kerf.input.value = formatLength(material.kerf, this.units, false);
    this.clearance.input.value = formatLength(material.joint_clearance, this.units, false);
    this.sheetWidth.input.value = formatLength(material.sheet.width, this.units, false);
    this.sheetLength.input.value = formatLength(material.sheet.length, this.units, false);
    for (const field of [this.thickness, this.kerf, this.clearance, this.sheetWidth, this.sheetLength]) {
      field.unit.textContent = this.units;
    }
    for (const [units, button] of this.unitButtons) {
      button.setAttribute("aria-pressed", String(units === this.units));
    }
    this.fillLibrary(material);
    this.frame.fail(null);
  }

  private fillLibrary(material: Material) {
    this.libraryTitle.textContent = `Library (${this.shelf.length})`;
    const kept = this.shelf.find((e) => e.name === material.name);
    const same = kept && sameNumbers(kept, material);
    this.keep.textContent = same ? `${material.name} is in the library` : kept ? `Update ${material.name} in library` : `Save ${material.name} to library`;
    this.entries.replaceChildren(
      ...this.shelf.map((entry) => {
        const row = document.createElement("li");
        row.className = "library-entry";
        if (this.removing === entry.name) {
          const ask = document.createElement("span");
          ask.className = "library-name";
          ask.textContent = `Remove ${entry.name}?`;
          const yes = rowButton("Remove", "danger");
          yes.addEventListener("click", () => void this.frame.run(() => this.actions.removeFromLibrary(entry.name)));
          const no = rowButton("Keep");
          no.addEventListener("click", () => {
            this.removing = null;
            this.fill();
          });
          row.append(ask, yes, no);
          return row;
        }
        const name = document.createElement("span");
        name.className = "library-name";
        const title = document.createElement("span");
        title.textContent = entry.name;
        const size = document.createElement("span");
        size.className = "part-size";
        size.textContent = `${formatLength(entry.thickness, this.units)} thick, kerf ${formatLength(entry.kerf, this.units)}`;
        name.append(title, size);
        const add = rowButton("Add");
        add.setAttribute("aria-label", `Add ${entry.name} to this design`);
        add.addEventListener("click", () => void this.frame.run(() => this.actions.addFromLibrary(entry.name)));
        const remove = rowButton("", "icon");
        remove.innerHTML = icon("close", 16);
        remove.setAttribute("aria-label", `Remove ${entry.name} from the library`);
        remove.addEventListener("click", () => {
          this.removing = entry.name;
          this.fill();
        });
        row.append(name, add, remove);
        return row;
      }),
    );
    this.frame.settle();
  }

  private commitName() {
    const name = this.name.input.value.trim();
    if (!name) {
      this.fill();
      return;
    }
    this.withMaterial((m) => this.actions.rename(m.id, name));
  }

  /** Send what was typed to the core. */
  private commit() {
    const thickness = parseLength(this.thickness.input.value, this.units);
    const kerf = parseLength(this.kerf.input.value, this.units);
    if (thickness === null || kerf === null) {
      this.frame.fail(`${thickness === null ? "Thickness" : "Kerf"} must be a number`);
      return;
    }
    this.withMaterial((m) => this.actions.setNumbers(m.id, thickness, kerf));
  }

  /** Send the typed joint clearance to the core. */
  private commitClearance() {
    const clearance = parseLength(this.clearance.input.value, this.units);
    if (clearance === null) {
      this.frame.fail("Joint clearance must be a number");
      return;
    }
    this.withMaterial((m) => this.actions.setClearance(m.id, clearance));
  }

  /** Send the typed sheet size to the core. */
  private commitSheet() {
    const width = parseLength(this.sheetWidth.input.value, this.units);
    const length = parseLength(this.sheetLength.input.value, this.units);
    if (width === null || length === null) {
      this.frame.fail(`${width === null ? "Sheet width" : "Sheet length"} must be a number`);
      return;
    }
    this.withMaterial((m) => this.actions.setSheet(m.id, width, length));
  }
}

function sameNumbers(a: LibraryEntry, b: LibraryEntry): boolean {
  return (
    a.thickness === b.thickness &&
    a.kerf === b.kerf &&
    a.joint_clearance === b.joint_clearance &&
    a.grain === b.grain &&
    a.sheet.width === b.sheet.width &&
    a.sheet.length === b.sheet.length
  );
}

function cardButton(label: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "card-button";
  button.textContent = label;
  return button;
}

function rowButton(label: string, kind = ""): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = `library-button ${kind}`.trim();
  button.textContent = label;
  return button;
}
