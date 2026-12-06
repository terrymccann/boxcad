// The card shown while the Polygon box tool is in use: how many sides the box
// has and its outside sizes, as exact numbers, and the button that finishes it.

import type { PolygonSize, Units } from "./api";
import { CardFrame, numberField, onCommit } from "./fields";
import type { PolygonBoxShape } from "./tools";
import { formatLength, parseLength } from "./units";

export interface PolygonToolActions {
  /** How many sides the box has. Rejects with the reason if refused. */
  setSides(sides: number): Promise<void>;
  /** One outside size in millimeters; the others follow. Rejects with the reason if refused. */
  setSize(size: PolygonSize): Promise<void>;
  /** Box height in millimeters. Rejects with the reason if refused. */
  setHeight(height: number): Promise<void>;
  /** The box is finished. */
  done(): void;
  /** The card was closed by hand. */
  closed(): void;
}

export class PolygonToolCard {
  private frame: CardFrame;
  private sides = numberField("Sides");
  private side = numberField("Side length");
  private width = numberField("Box width");
  private length = numberField("Box length");
  private height = numberField("Box height");
  private caption = document.createElement("p");
  private done = document.createElement("button");
  private shape: PolygonBoxShape | null = null;
  /** How many sides the next box will have, while none is being drawn. */
  private next = 6;
  private units: Units = "mm";

  constructor(host: HTMLElement, private actions: PolygonToolActions) {
    this.frame = new CardFrame(host, "Polygon box tool settings", actions.closed);
    this.frame.title.textContent = "New polygon box";
    this.caption.className = "card-caption";
    this.sides.input.inputMode = "numeric";
    this.done.type = "button";
    this.done.className = "card-button primary";
    this.done.textContent = "Done";
    this.done.addEventListener("click", () => this.actions.done());
    onCommit(this.sides.input, () => this.commitSides(), () => this.fill());
    onCommit(this.side.input, () => this.commitSize("Side length", this.side.input, (v) => ({ side_length: v })), () => this.fill());
    onCommit(this.width.input, () => this.commitSize("Box width", this.width.input, (v) => ({ box_width: v })), () => this.fill());
    onCommit(this.length.input, () => this.commitSize("Box length", this.length.input, (v) => ({ box_length: v })), () => this.fill());
    onCommit(this.height.input, () => this.commitHeight(), () => this.fill());
    this.frame.body.append(this.sides.row, this.side.row, this.width.row, this.length.row, this.height.row, this.caption, this.done);
    this.fill();
  }

  setOpen(open: boolean) {
    this.frame.setOpen(open);
  }

  /** Show the box being drawn, or that there is none yet and how many sides the next will have. */
  update(shape: PolygonBoxShape | null, sides: number, units: Units) {
    this.shape = shape;
    this.next = sides;
    this.units = units;
    this.fill();
  }

  private fill() {
    const sized = [this.side, this.width, this.length, this.height];
    const shape = this.shape;
    for (const field of sized) field.row.hidden = !shape;
    this.done.hidden = !shape;
    this.sides.input.value = String(shape?.sides ?? this.next);
    this.sides.unit.textContent = "";
    this.caption.textContent = shape
      ? "These are outside sizes. Side length, box width and box length each set the other two. Box length runs from the front side straight across to the back."
      : "Press where the middle of the box goes and drag outward. From 3 to 12 sides.";
    if (shape) {
      [shape.sideLength, shape.width, shape.length, shape.height].forEach((value, i) => {
        sized[i].input.value = formatLength(value, this.units, false);
        sized[i].unit.textContent = this.units;
      });
    }
    this.frame.fail(null);
  }

  private commitSides() {
    const typed = this.sides.input.value.trim();
    const sides = /^\d+$/.test(typed) ? Number(typed) : NaN;
    if (!Number.isInteger(sides)) {
      this.frame.fail("Sides must be a whole number");
      return;
    }
    void this.frame.run(() => this.actions.setSides(sides));
  }

  private commitSize(name: string, input: HTMLInputElement, size: (mm: number) => PolygonSize) {
    const typed = parseLength(input.value, this.units);
    if (typed === null) {
      this.frame.fail(`${name} must be a number`);
      return;
    }
    void this.frame.run(() => this.actions.setSize(size(typed)));
  }

  private commitHeight() {
    const typed = parseLength(this.height.input.value, this.units);
    if (typed === null) {
      this.frame.fail("Box height must be a number");
      return;
    }
    void this.frame.run(() => this.actions.setHeight(typed));
  }
}
