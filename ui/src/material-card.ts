// The material card: the sheet's measured thickness and the laser's kerf, as
// exact numbers, and the units lengths are shown in. It opens from the readout
// pill.

import type { Material, Snapshot, Units } from "./api";
import { CardFrame, numberField, onCommit, staticField } from "./fields";
import { formatLength, parseLength } from "./units";

export interface MaterialActions {
  /** Thickness and kerf in millimeters. Rejects with the reason if refused. */
  setNumbers(id: number, thickness: number, kerf: number): Promise<void>;
  /** The extra room cut into slots and notches, in millimeters. */
  setClearance(id: number, clearance: number): Promise<void>;
  /** Sheet width and length in millimeters. */
  setSheet(id: number, width: number, length: number): Promise<void>;
  setUnits(units: Units): Promise<void>;
  closed(): void;
}

export class MaterialCard {
  private frame: CardFrame;
  private name = staticField("Name");
  private thickness = numberField("Thickness");
  private kerf = numberField("Kerf");
  private clearance = numberField("Joint clearance");
  private sheetWidth = numberField("Sheet width");
  private sheetLength = numberField("Sheet length");
  private unitButtons = new Map<Units, HTMLButtonElement>();
  private material: Material | null = null;
  private units: Units = "mm";

  constructor(host: HTMLElement, private actions: MaterialActions) {
    this.frame = new CardFrame(host, "Material settings", actions.closed);
    this.frame.title.textContent = "Material";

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

    for (const field of [this.thickness, this.kerf]) {
      onCommit(field.input, () => this.commit(), () => this.fill());
    }
    onCommit(this.clearance.input, () => this.commitClearance(), () => this.fill());
    for (const field of [this.sheetWidth, this.sheetLength]) {
      onCommit(field.input, () => this.commitSheet(), () => this.fill());
    }
    this.frame.body.append(
      this.name.row,
      this.thickness.row,
      this.kerf.row,
      this.clearance.row,
      this.sheetWidth.row,
      this.sheetLength.row,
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
    this.material = snapshot.materials[0] ?? null;
    this.units = snapshot.display_units;
    if (!this.material) this.setOpen(false);
    this.fill();
  }

  /** Show the design's current values, dropping anything half-typed. */
  private fill() {
    const material = this.material;
    if (!material) return;
    this.name.value.textContent = material.name;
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
    this.frame.fail(null);
  }

  /** Send what was typed to the core. */
  private commit() {
    const material = this.material;
    if (!material) return;
    const thickness = parseLength(this.thickness.input.value, this.units);
    const kerf = parseLength(this.kerf.input.value, this.units);
    if (thickness === null || kerf === null) {
      this.frame.fail(`${thickness === null ? "Thickness" : "Kerf"} must be a number`);
      return;
    }
    void this.frame.run(() => this.actions.setNumbers(material.id, thickness, kerf));
  }

  /** Send the typed joint clearance to the core. */
  private commitClearance() {
    const material = this.material;
    if (!material) return;
    const clearance = parseLength(this.clearance.input.value, this.units);
    if (clearance === null) {
      this.frame.fail("Joint clearance must be a number");
      return;
    }
    void this.frame.run(() => this.actions.setClearance(material.id, clearance));
  }

  /** Send the typed sheet size to the core. */
  private commitSheet() {
    const material = this.material;
    if (!material) return;
    const width = parseLength(this.sheetWidth.input.value, this.units);
    const length = parseLength(this.sheetLength.input.value, this.units);
    if (width === null || length === null) {
      this.frame.fail(`${width === null ? "Sheet width" : "Sheet length"} must be a number`);
      return;
    }
    void this.frame.run(() => this.actions.setSheet(material.id, width, length));
  }
}
