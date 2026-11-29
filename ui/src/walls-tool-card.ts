// The card shown while the Walls tool is in use: the box height of the walls
// being raised, as an exact number, and the button that finishes them.

import type { Units } from "./api";
import { CardFrame, numberField, onCommit } from "./fields";
import { formatLength, parseLength } from "./units";

export interface WallsToolActions {
  /** Box height in millimeters. Rejects with the reason if refused. */
  setHeight(height: number): Promise<void>;
  /** The walls are finished. */
  done(): void;
  /** The card was closed by hand. */
  closed(): void;
}

export class WallsToolCard {
  private frame: CardFrame;
  private height = numberField("Box height");
  private caption = document.createElement("p");
  private done = document.createElement("button");
  private value: number | null = null;
  private units: Units = "mm";

  constructor(host: HTMLElement, private actions: WallsToolActions) {
    this.frame = new CardFrame(host, "Walls tool settings", actions.closed);
    this.frame.title.textContent = "New walls";
    this.caption.className = "card-caption";
    this.done.type = "button";
    this.done.className = "card-button primary";
    this.done.textContent = "Done";
    this.done.addEventListener("click", () => this.actions.done());
    onCommit(this.height.input, () => this.commit(), () => this.fill());
    this.frame.body.append(this.height.row, this.caption, this.done);
    this.fill();
  }

  setOpen(open: boolean) {
    this.frame.setOpen(open);
  }

  /** Show the walls being raised, or that there are none yet. */
  update(height: number | null, units: Units) {
    this.value = height;
    this.units = units;
    this.fill();
  }

  private fill() {
    const raised = this.value !== null;
    this.height.row.hidden = this.done.hidden = !raised;
    this.caption.textContent = raised
      ? "From the floor's underside to the top of the walls."
      : "Press a floor and drag up to raise walls all round it. Press one of its edges for a single wall.";
    if (this.value !== null) {
      this.height.input.value = formatLength(this.value, this.units, false);
      this.height.unit.textContent = this.units;
    }
    this.frame.fail(null);
  }

  private commit() {
    const height = parseLength(this.height.input.value, this.units);
    if (height === null) this.frame.fail("Box height must be a number");
    else void this.frame.run(() => this.actions.setHeight(height));
  }
}
