// The card shown while the Move or Copy tool is in use: how far the panel
// being moved has gone, as exact numbers that can be typed.

import type { Units, Vec3 } from "./api";
import { CardFrame, numberField, onCommit, staticField } from "./fields";
import type { Moving } from "./tools";
import { formatLength, parseLength } from "./units";

export interface MoveActions {
  /** Put the panel this far, in millimeters, from where it was picked up. Rejects with the reason if refused. */
  setBy(by: Vec3): Promise<void>;
  /** The card was closed by hand. */
  closed(): void;
}

const NAMES = ["Right", "Back", "Up"];

export class MoveCard {
  private frame: CardFrame;
  private panel = staticField("Panel");
  private fields = NAMES.map((name) => numberField(name));
  private caption = document.createElement("p");
  private moving: Moving | null = null;
  private units: Units = "mm";
  private copies = false;

  constructor(host: HTMLElement, private actions: MoveActions) {
    this.frame = new CardFrame(host, "Move tool settings", actions.closed);
    this.caption.className = "card-caption";
    for (const field of this.fields) onCommit(field.input, () => this.commit(), () => this.fill());
    this.frame.body.append(this.panel.row, ...this.fields.map((f) => f.row), this.caption);
  }

  /** Open for the Move tool or the Copy tool, or close. */
  setOpen(open: boolean, copies = false) {
    this.copies = copies;
    this.frame.title.textContent = copies ? "Copy" : "Move";
    this.fill();
    this.frame.setOpen(open);
  }

  /** Show the panel being moved, or that there is none yet. */
  update(moving: Moving | null, units: Units) {
    this.moving = moving;
    this.units = units;
    this.fill();
  }

  private fill() {
    const moving = this.moving;
    this.panel.row.hidden = !moving;
    for (const field of this.fields) field.row.hidden = !moving;
    this.caption.textContent = moving
      ? "How far it has moved. A minus goes the other way."
      : this.copies
        ? "Drag a panel to pull a copy off it."
        : "Drag a panel to move it.";
    if (moving) {
      this.panel.value.textContent = moving.name;
      this.fields.forEach((field, k) => {
        field.input.value = formatLength(moving.by[k], this.units, false);
        field.unit.textContent = this.units;
      });
    }
    this.frame.fail(null);
  }

  private commit() {
    const typed = this.fields.map((f) => parseLength(f.input.value, this.units));
    const bad = typed.findIndex((v) => v === null);
    if (bad >= 0) {
      this.frame.fail(`${NAMES[bad]} must be a number`);
      return;
    }
    void this.frame.run(() => this.actions.setBy(typed as Vec3));
  }
}
