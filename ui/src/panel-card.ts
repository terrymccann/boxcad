// The panel card: the selected panel's exact width and length, and a way to
// delete it. It is open only while a panel is selected.

import type { PanelView, Snapshot, Units } from "./api";
import { CardFrame, numberField, onCommit, staticField } from "./fields";
import { formatLength, parseLength } from "./units";

export interface PanelActions {
  /** Width and length in millimeters. Rejects with the reason if refused. */
  setSize(id: number, width: number, length: number): Promise<void>;
  delete(id: number): Promise<void>;
  /** The card was closed, so nothing should stay selected. */
  closed(): void;
}

export class PanelCard {
  private frame: CardFrame;
  private width = numberField("Width");
  private length = numberField("Length");
  private material = staticField("Material");
  private thickness = staticField("Thickness");
  private panel: PanelView | null = null;
  private units: Units = "mm";

  constructor(host: HTMLElement, private actions: PanelActions) {
    this.frame = new CardFrame(host, "Panel settings", actions.closed);

    const remove = document.createElement("button");
    remove.type = "button";
    remove.className = "card-button danger";
    remove.textContent = "Delete panel";
    remove.addEventListener("click", () => {
      const panel = this.panel;
      if (panel) void this.frame.run(() => this.actions.delete(panel.id));
    });

    for (const field of [this.width, this.length]) {
      onCommit(field.input, () => this.commit(), () => this.fill());
    }
    this.frame.body.append(this.width.row, this.length.row, this.material.row, this.thickness.row, remove);
  }

  /** Show the selected panel, or close if there is none. */
  update(snapshot: Snapshot, selected: number | null, { focus = false } = {}) {
    this.panel = snapshot.scene.panels.find((p) => p.id === selected) ?? null;
    this.units = snapshot.display_units;
    this.frame.setOpen(this.panel !== null);
    this.fill();
    if (focus && this.panel?.rectangular) this.width.input.focus();
  }

  /** Show the panel's current values, dropping anything half-typed. */
  private fill() {
    const panel = this.panel;
    if (!panel) return;
    this.frame.title.textContent = panel.name;
    this.width.row.hidden = this.length.row.hidden = !panel.rectangular;
    // A field being typed in keeps its text while a drag elsewhere updates the rest.
    this.width.input.value = formatLength(panel.size[0], this.units, false);
    this.length.input.value = formatLength(panel.size[1], this.units, false);
    this.width.unit.textContent = this.length.unit.textContent = this.units;
    this.material.value.textContent = panel.material;
    this.thickness.value.textContent = formatLength(panel.thickness, this.units);
    this.frame.fail(null);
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
