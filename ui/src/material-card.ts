// The material card: the design's materials, one shown at a time. For the one
// shown: its name, the sheet's measured thickness, the laser's kerf and the
// sheet's size, as exact numbers. New panels are drawn in the one shown. It
// also holds the room each fit of joint needs with the fit test that finds it,
// the library of materials kept on this machine, and the units lengths are
// shown in. It opens from the readout pill.

import type { FitStrip, LibraryEntry, Material, Snapshot, Units } from "./api";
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
  /** The extra room cut into the slots and notches of a press, a snug and a loose joint, in millimeters. */
  setFits(id: number, press: number, snug: number, loose: number): Promise<void>;
  /** Ask where, then write this material's fit test strip. */
  saveFitTest(id: number, name: string, format: "svg" | "lbrn2"): Promise<void>;
  /** Set kerf and fits from the first slot of each row the key's tab went into. Null leaves a row out. */
  applyFitTest(id: number, kerfSlot: number | null, thicknessSlot: number | null): Promise<void>;
  /** Sheet width and length in millimeters. */
  setSheet(id: number, width: number, length: number): Promise<void>;
  /** Keep a copy of this material in the library on this machine. */
  saveToLibrary(id: number): Promise<void>;
  /** Copy a library entry into the design. */
  addFromLibrary(name: string): Promise<void>;
  removeFromLibrary(name: string): Promise<void>;
  /** The area the laser can cut, in millimeters, or null for no limit. Rejects with the reason if refused. */
  setBed(bed: { width: number; length: number } | null): Promise<void>;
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
  private fit = document.createElement("details");
  private fitTitle = document.createElement("summary");
  private press = numberField("Press fit");
  private snug = numberField("Snug fit");
  private loose = numberField("Loose fit");
  private picture = document.createElement("div");
  private kerfRow = selectField("Top row");
  private thicknessRow = selectField("Bottom row");
  private strip: FitStrip | null = null;
  private machine = document.createElement("details");
  private machineTitle = document.createElement("summary");
  private bedWidth = numberField("Bed width");
  private bedLength = numberField("Bed length");
  private bed: { width: number; length: number } | null = null;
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
    for (const field of [this.press, this.snug, this.loose]) {
      onCommit(field.input, () => this.commitFits(), () => this.fill());
    }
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

    // The room each fit needs, and the test strip that finds it.
    this.fit.className = "library";
    const room = document.createElement("p");
    room.className = "card-caption";
    room.textContent = "Extra room cut into slots and notches, for each fit a joint can have.";
    const test = document.createElement("h3");
    test.textContent = "Fit test";
    const how = document.createElement("ol");
    how.className = "card-steps";
    for (const step of [
      "Save the strip and cut it from this material, with kerf offset off in your laser software.",
      "Push the key's tab into the top row, starting at the end with the cut-off corner. Choose the first slot it goes into with a firm push.",
      "Turn the key a quarter turn and do the same in the bottom row.",
    ]) {
      const item = document.createElement("li");
      item.textContent = step;
      how.appendChild(item);
    }
    this.picture.className = "fit-picture";
    const saves = document.createElement("div");
    saves.className = "card-buttons";
    for (const [format, label] of [["svg", "Save SVG"], ["lbrn2", "Save LightBurn"]] as const) {
      const save = cardButton(label);
      save.setAttribute("aria-label", `Save the fit test strip as ${format === "svg" ? "an SVG drawing" : "a LightBurn project"}`);
      save.addEventListener("click", () => this.withMaterial((m) => this.actions.saveFitTest(m.id, m.name, format)));
      saves.appendChild(save);
    }
    for (const row of [this.kerfRow, this.thicknessRow]) row.select.addEventListener("change", () => this.drawStrip());
    const apply = cardButton("Apply fit test");
    apply.addEventListener("click", () => {
      const pick = (select: HTMLSelectElement) => (select.value ? Number(select.value) : null);
      const [kerf, thickness] = [pick(this.kerfRow.select), pick(this.thicknessRow.select)];
      if (kerf === null && thickness === null) {
        this.frame.fail("Choose a slot in at least one row first");
        return;
      }
      this.withMaterial(async (m) => {
        await this.actions.applyFitTest(m.id, kerf, thickness);
        this.kerfRow.select.value = this.thicknessRow.select.value = "";
        this.drawStrip();
      });
    });
    this.fit.append(this.fitTitle, room, this.press.row, this.snug.row, this.loose.row, test, how, this.picture, saves, this.kerfRow.row, this.thicknessRow.row, apply);
    this.fit.addEventListener("toggle", () => this.frame.settle());

    // The laser's bed: a setting of the machine, not of the material shown.
    this.machine.className = "library";
    const reach = document.createElement("p");
    reach.className = "card-caption";
    reach.textContent =
      "The area your laser can cut. Parts are laid out on the smaller of this and each material's sheet. Kept on this computer, for every design.";
    for (const field of [this.bedWidth, this.bedLength]) {
      field.input.placeholder = "No limit";
      onCommit(field.input, () => this.commitBed(), () => this.fill());
    }
    const noLimit = cardButton("No limit");
    noLimit.setAttribute("aria-label", "Lay parts out on whole sheets, whatever the laser bed's size");
    noLimit.addEventListener("click", () => void this.frame.run(() => this.actions.setBed(null)));
    this.machine.append(this.machineTitle, reach, this.bedWidth.row, this.bedLength.row, noLimit);
    this.machine.addEventListener("toggle", () => this.frame.settle());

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
      this.sheetWidth.row,
      this.sheetLength.row,
      pair,
      this.fit,
      this.machine,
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
    this.bed = snapshot.bed;
    // A different material, or a new thickness, means a different strip: old picks no longer apply.
    const strip = snapshot.fit_strip;
    if (JSON.stringify(strip) !== JSON.stringify(this.strip)) {
      this.strip = strip;
      this.fillSlots();
    }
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
    this.press.input.value = formatLength(material.press_clearance, this.units, false);
    this.snug.input.value = formatLength(material.joint_clearance, this.units, false);
    this.loose.input.value = formatLength(material.loose_clearance, this.units, false);
    this.fitTitle.textContent = `Fit: snug ${formatLength(material.joint_clearance, this.units)}`;
    this.drawStrip();
    this.sheetWidth.input.value = formatLength(material.sheet.width, this.units, false);
    this.sheetLength.input.value = formatLength(material.sheet.length, this.units, false);
    const size = (side: number) => formatLength(side, this.units, false);
    this.bedWidth.input.value = this.bed ? size(this.bed.width) : "";
    this.bedLength.input.value = this.bed ? size(this.bed.length) : "";
    this.machineTitle.textContent = this.bed
      ? `Laser bed: ${size(this.bed.width)} × ${formatLength(this.bed.length, this.units)}`
      : "Laser bed: no limit";
    for (const field of [this.thickness, this.kerf, this.press, this.snug, this.loose, this.sheetWidth, this.sheetLength, this.bedWidth, this.bedLength]) {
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

  /** Send the typed room for each fit to the core. */
  private commitFits() {
    const [press, snug, loose] = [this.press, this.snug, this.loose].map((f) => parseLength(f.input.value, this.units));
    if (press === null || snug === null || loose === null) {
      this.frame.fail(`${press === null ? "Press fit" : snug === null ? "Snug fit" : "Loose fit"} must be a number`);
      return;
    }
    this.withMaterial((m) => this.actions.setFits(m.id, press, snug, loose));
  }

  /** Send the typed bed size to the core, once both sides are typed. */
  private commitBed() {
    const [typedWidth, typedLength] = [this.bedWidth.input.value.trim(), this.bedLength.input.value.trim()];
    // One side typed and the other still empty: wait for the other.
    if (!typedWidth || !typedLength) {
      this.frame.fail(null);
      return;
    }
    const width = parseLength(typedWidth, this.units);
    const length = parseLength(typedLength, this.units);
    if (width === null || length === null) {
      this.frame.fail(`${width === null ? "Bed width" : "Bed length"} must be a number`);
      return;
    }
    void this.frame.run(() => this.actions.setBed({ width, length }));
  }

  /** List each row's slots to choose from, with nothing chosen. */
  private fillSlots() {
    const strip = this.strip;
    if (!strip) return;
    const kerfs = strip.kerfs.map((kerf, i) => ({ value: String(i + 1), label: `Slot ${i + 1}: kerf ${formatLength(kerf, this.units)}` }));
    const slots = strip.thickness_slots.map((_, i) => ({ value: String(i + 1), label: `Slot ${i + 1}` }));
    setChoices(this.kerfRow.select, [{ value: "", label: "Not tried" }, ...kerfs], "");
    setChoices(this.thicknessRow.select, [{ value: "", label: "Not tried" }, ...slots], "");
  }

  /** Picture the strip as it is cut, with the chosen slot of each row marked. */
  private drawStrip() {
    const strip = this.strip;
    if (!strip) {
      this.picture.replaceChildren();
      return;
    }
    const [width, height] = strip.size;
    // The drawing's y runs up; the screen's runs down.
    const points = (path: [number, number][]) => path.map(([x, y]) => `${x},${height - y}`).join(" ");
    const picked = [Number(this.kerfRow.select.value) - 1, Number(this.thicknessRow.select.value) - 1];
    const slot = (r: { min: [number, number]; max: [number, number] }, on: boolean) =>
      `<rect class="${on ? "picked" : ""}" x="${r.min[0]}" y="${height - r.max[1]}" width="${r.max[0] - r.min[0]}" height="${r.max[1] - r.min[1]}"/>`;
    this.picture.innerHTML =
      `<svg viewBox="-1 -1 ${width + 2} ${height + 2}" role="img" aria-label="The fit test strip: two rows of slots, and the key with its tab">` +
      `<polygon points="${points(strip.outline)}"/><polygon points="${points(strip.key)}"/>` +
      strip.kerf_slots.map((r, i) => slot(r, i === picked[0])).join("") +
      strip.thickness_slots.map((r, i) => slot(r, i === picked[1])).join("") +
      "</svg>";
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
    a.press_clearance === b.press_clearance &&
    a.loose_clearance === b.loose_clearance &&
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
