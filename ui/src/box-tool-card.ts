// The card shown while the Box tool is in use: the outside size of the box
// being drawn, as exact numbers, and the button that finishes it.

import type { Units } from "./api";
import { CardFrame, numberField, onCommit } from "./fields";
import { sizeOf, type BoxShape } from "./tools";
import { formatLength, parseLength } from "./units";

export interface BoxToolActions {
  /** Outside sizes in millimeters. Rejects with the reason if refused. */
  setSize(width: number, length: number, height: number): Promise<void>;
  /** The box is finished. */
  done(): void;
  /** The card was closed by hand. */
  closed(): void;
}

export class BoxToolCard {
  private frame: CardFrame;
  private width = numberField("Box width");
  private length = numberField("Box length");
  private height = numberField("Box height");
  private caption = document.createElement("p");
  private done = document.createElement("button");
  private shape: BoxShape | null = null;
  private units: Units = "mm";

  constructor(host: HTMLElement, private actions: BoxToolActions) {
    this.frame = new CardFrame(host, "Box tool settings", actions.closed);
    this.frame.title.textContent = "New box";
    this.caption.className = "card-caption";
    this.done.type = "button";
    this.done.className = "card-button primary";
    this.done.textContent = "Done";
    this.done.addEventListener("click", () => this.actions.done());
    for (const field of [this.width, this.length, this.height]) {
      onCommit(field.input, () => this.commit(), () => this.fill());
    }
    this.frame.body.append(this.width.row, this.length.row, this.height.row, this.caption, this.done);
    this.fill();
  }

  setOpen(open: boolean) {
    this.frame.setOpen(open);
  }

  /** Show the box being drawn, or that there is none yet. */
  update(shape: BoxShape | null, units: Units) {
    this.shape = shape;
    this.units = units;
    this.fill();
  }

  private fill() {
    const fields = [this.width, this.length, this.height];
    const drawn = this.shape !== null;
    for (const field of fields) field.row.hidden = !drawn;
    this.done.hidden = !drawn;
    this.caption.textContent = drawn
      ? "These are outside sizes."
      : "Drag on the ground to draw the outside of the box.";
    if (this.shape) {
      const sizes = sizeOf(this.shape);
      fields.forEach((field, i) => {
        field.input.value = formatLength(sizes[i], this.units, false);
        field.unit.textContent = this.units;
      });
    }
    this.frame.fail(null);
  }

  private commit() {
    const typed = [this.width, this.length, this.height].map((f) => parseLength(f.input.value, this.units));
    const names = ["Box width", "Box length", "Box height"];
    const bad = typed.findIndex((v) => v === null);
    if (bad >= 0) {
      this.frame.fail(`${names[bad]} must be a number`);
      return;
    }
    const [width, length, height] = typed as number[];
    void this.frame.run(() => this.actions.setSize(width, length, height));
  }
}
