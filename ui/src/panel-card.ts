// The panel card: the selected panel's exact width and length, the material
// it is cut from, and a way to delete it. With several panels selected it
// shows what they share: their material, and a way to delete them all. It is
// open only while something is selected.

import type { Material, PanelView, PolygonSize, Snapshot, Units } from "./api";
import { CardFrame, numberField, onCommit, selectField, setChoices, staticField } from "./fields";
import { dividerEnd } from "./tools";
import { formatLength, parseLength } from "./units";

export interface PanelActions {
  /** Width and length in millimeters. Rejects with the reason if refused. */
  setSize(id: number, width: number, length: number): Promise<void>;
  /** Resize a polygon box's floor by one of its outside sizes; the others follow. */
  setPolygonSize(id: number, size: PolygonSize): Promise<void>;
  /** Put a divider's nearer face a distance from the start of its space, and choose what it keeps. */
  setDividerPlace(id: number, distance: number, keepShare: boolean): Promise<void>;
  /** Cut these panels from another of the design's materials. */
  setMaterial(ids: number[], material: number): Promise<void>;
  /** Delete these panels as one step. */
  delete(ids: number[]): Promise<void>;
  /** The card was closed, so nothing should stay selected. */
  closed(): void;
}

export class PanelCard {
  private frame: CardFrame;
  private width = numberField("Width");
  private length = numberField("Length");
  private sides = staticField("Sides");
  private side = numberField("Side length");
  private boxWidth = numberField("Box width");
  private boxLength = numberField("Box length");
  private polygonCaption = document.createElement("p");
  private place = numberField("From the front");
  private keeps = document.createElement("div");
  private keepButtons = new Map<boolean, HTMLButtonElement>();
  private keepsCaption = document.createElement("p");
  private material = selectField("Material");
  private thickness = staticField("Thickness");
  private remove = document.createElement("button");
  /** The one selected panel, if exactly one is. */
  private panel: PanelView | null = null;
  /** Every selected panel. */
  private panels: PanelView[] = [];
  private materials: Material[] = [];
  private units: Units = "mm";

  constructor(host: HTMLElement, private actions: PanelActions) {
    this.frame = new CardFrame(host, "Panel settings", actions.closed);

    const remove = this.remove;
    remove.type = "button";
    remove.className = "card-button danger";
    remove.addEventListener("click", () => {
      const ids = this.panels.map((p) => p.id);
      if (ids.length) void this.frame.run(() => this.actions.delete(ids));
    });
    this.material.select.addEventListener("change", () => {
      const ids = this.panels.map((p) => p.id);
      const material = Number(this.material.select.value);
      if (ids.length) void this.frame.run(() => this.actions.setMaterial(ids, material));
    });

    for (const field of [this.width, this.length]) {
      onCommit(field.input, () => this.commit(), () => this.fill());
    }
    // The floor of a polygon box: any one of its outside sizes sets the others.
    onCommit(this.side.input, () => this.commitPolygon("Side length", this.side.input, (v) => ({ side_length: v })), () => this.fill());
    onCommit(this.boxWidth.input, () => this.commitPolygon("Box width", this.boxWidth.input, (v) => ({ box_width: v })), () => this.fill());
    onCommit(this.boxLength.input, () => this.commitPolygon("Box length", this.boxLength.input, (v) => ({ box_length: v })), () => this.fill());
    this.polygonCaption.className = "card-caption";
    this.polygonCaption.textContent = "Outside sizes. Each sets the other two, and the walls follow.";
    // A divider held between two walls: where it stands, and what it keeps when the box changes size.
    onCommit(this.place.input, () => this.commitPlace(), () => this.fill());
    this.keeps.className = "segmented tall";
    this.keeps.setAttribute("role", "group");
    this.keeps.setAttribute("aria-label", "What the divider keeps when the box changes size");
    for (const [share, label] of [[false, "Distance"], [true, "Share"]] as const) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.addEventListener("click", () => this.sendPlace(share));
      this.keepButtons.set(share, button);
      this.keeps.appendChild(button);
    }
    this.keepsCaption.className = "card-caption";
    this.frame.body.append(
      this.width.row,
      this.length.row,
      this.sides.row,
      this.side.row,
      this.boxWidth.row,
      this.boxLength.row,
      this.polygonCaption,
      this.place.row,
      this.keeps,
      this.keepsCaption,
      this.material.row,
      this.thickness.row,
      remove,
    );
  }

  /** Show the selected panels, or close if there are none. */
  update(snapshot: Snapshot, selection: number[], { focus = false } = {}) {
    this.panels = snapshot.scene.panels.filter((p) => selection.includes(p.id));
    this.panel = this.panels.length === 1 ? this.panels[0] : null;
    this.materials = snapshot.materials;
    this.units = snapshot.display_units;
    this.frame.setOpen(this.panels.length > 0);
    this.fill();
    if (focus && this.panel?.rectangular) this.width.input.focus();
  }

  /** Show the panel's current values, dropping anything half-typed. */
  private fill() {
    if (!this.panels.length) return;
    // What the selected panels share: one material, or none in common.
    const shared = this.panels.every((p) => p.material_id === this.panels[0].material_id) ? this.panels[0] : null;
    const choices = this.materials.map((m) => ({ value: String(m.id), label: `${m.name}, ${formatLength(m.thickness, this.units)}` }));
    setChoices(this.material.select, choices, shared && String(shared.material_id), "Mixed");
    this.thickness.row.hidden = !shared;
    if (shared) this.thickness.value.textContent = formatLength(shared.thickness, this.units);
    const several = this.panels.length > 1;
    this.remove.textContent = several ? `Delete ${this.panels.length} panels` : "Delete panel";
    this.frame.fail(null);
    const panel = this.panel;
    if (!panel) {
      this.frame.title.textContent = `${this.panels.length} panels`;
      for (const part of [this.width.row, this.length.row, this.place.row, this.keeps, this.keepsCaption, ...this.polygonParts()]) part.hidden = true;
      return;
    }
    this.frame.title.textContent = panel.name;
    this.width.row.hidden = this.length.row.hidden = !panel.rectangular;
    // A floor with equal sides that is not a rectangle is sized as a polygon box's floor.
    const polygon = panel.rectangular ? null : panel.polygon;
    for (const part of this.polygonParts()) part.hidden = !polygon;
    if (polygon) {
      this.sides.value.textContent = String(polygon.sides);
      [polygon.side_length, polygon.box_width, polygon.box_length].forEach((value, i) => {
        const field = [this.side, this.boxWidth, this.boxLength][i];
        field.input.value = formatLength(value, this.units, false);
        field.unit.textContent = this.units;
      });
    }
    // A divider's width is set by the walls it runs between.
    const divides = panel.divides;
    if (divides) this.width.row.hidden = true;
    this.place.row.hidden = this.keeps.hidden = this.keepsCaption.hidden = !divides;
    if (divides) {
      this.place.label.textContent = dividerEnd(divides.across).replace(/^f/, "F");
      this.place.input.value = formatLength(divides.distance, this.units, false);
      this.place.unit.textContent = this.units;
      for (const [share, button] of this.keepButtons) button.setAttribute("aria-pressed", String(share === divides.keeps_share));
      this.keepsCaption.textContent = divides.keeps_share
        ? "Keeps its share of the space when the box changes size."
        : "Keeps this distance when the box changes size.";
    }
    // A field being typed in keeps its text while a drag elsewhere updates the rest.
    this.width.input.value = formatLength(panel.size[0], this.units, false);
    this.length.input.value = formatLength(panel.size[1], this.units, false);
    this.width.unit.textContent = this.length.unit.textContent = this.units;
  }

  private polygonParts(): HTMLElement[] {
    return [this.sides.row, this.side.row, this.boxWidth.row, this.boxLength.row, this.polygonCaption];
  }

  /** Send one typed size of a polygon box's floor to the core. */
  private commitPolygon(name: string, input: HTMLInputElement, size: (mm: number) => PolygonSize) {
    const panel = this.panel;
    if (!panel?.polygon) return;
    const typed = parseLength(input.value, this.units);
    if (typed === null) {
      this.frame.fail(`${name} must be a number`);
      return;
    }
    void this.frame.run(() => this.actions.setPolygonSize(panel.id, size(typed)));
  }

  private commitPlace() {
    const keeps = this.panel?.divides?.keeps_share ?? false;
    this.sendPlace(keeps);
  }

  /** Send the divider's typed distance and what it should keep. */
  private sendPlace(keepShare: boolean) {
    const panel = this.panel;
    if (!panel?.divides) return;
    const distance = parseLength(this.place.input.value, this.units);
    if (distance === null) {
      this.frame.fail("The distance must be a number");
      return;
    }
    void this.frame.run(() => this.actions.setDividerPlace(panel.id, distance, keepShare));
  }

  /** Send what was typed to the core. */
  private commit() {
    const panel = this.panel;
    if (!panel) return;
    const width = parseLength(this.width.input.value, this.units);
    const length = parseLength(this.length.input.value, this.units);
    if (width === null || length === null) {
      this.frame.fail(`${width === null ? "Width" : "Length"} must be a number`);
      return;
    }
    void this.frame.run(() => this.actions.setSize(panel.id, width, length));
  }
}
