// The joint card: how two panels are joined where they meet. It is open while
// a joint is picked with the Joint tool.

import type { JointView, Units } from "./api";
import { CardFrame, numberField, onCommit, staticField } from "./fields";
import { formatLength, parseLength } from "./units";

export interface JointActions {
  /**
   * Set the joint between two panels. A null finger width or count leaves it
   * to the app. Rejects with the reason if refused.
   */
  set(a: number, b: number, kind: "finger" | "butt", fingerWidth: number | null, fingerCount: number | null): Promise<void>;
  /** The card was closed, so no joint should stay picked. */
  closed(): void;
}

export class JointCard {
  private frame: CardFrame;
  private between = staticField("Joins");
  private length = staticField("Length");
  private kinds = new Map<"finger" | "butt", HTMLButtonElement>();
  private width = numberField("Finger width");
  private count = numberField("Fingers");
  private note = document.createElement("div");
  private joint: JointView | null = null;
  private units: Units = "mm";

  constructor(host: HTMLElement, private actions: JointActions) {
    this.frame = new CardFrame(host, "Joint settings", actions.closed);
    this.frame.title.textContent = "Joint";

    const kindRow = document.createElement("div");
    kindRow.className = "segmented tall";
    kindRow.setAttribute("role", "group");
    kindRow.setAttribute("aria-label", "Kind of joint");
    for (const [kind, label] of [["finger", "Finger"], ["butt", "Butt, glued"]] as const) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.addEventListener("click", () => this.send(kind, null, null));
      this.kinds.set(kind, button);
      kindRow.appendChild(button);
    }
    this.count.input.inputMode = "numeric";
    onCommit(this.width.input, () => this.commitWidth(), () => this.fill());
    onCommit(this.count.input, () => this.commitCount(), () => this.fill());
    this.note.className = "note problem";
    this.frame.body.append(this.between.row, this.length.row, kindRow, this.width.row, this.count.row, this.note);
  }

  /** Show a joint, or close if there is none. */
  update(joint: JointView | null, units: Units) {
    this.joint = joint;
    this.units = units;
    this.frame.setOpen(joint !== null);
    this.fill();
  }

  private fill() {
    const joint = this.joint;
    if (!joint) return;
    this.between.value.textContent = `${joint.names[0]}, ${joint.names[1]}`;
    this.length.value.textContent = formatLength(joint.length, this.units);
    for (const [kind, button] of this.kinds) button.setAttribute("aria-pressed", String(kind === joint.kind));
    const fingers = joint.kind === "finger";
    this.width.row.hidden = this.count.row.hidden = !fingers;
    this.width.input.value = formatLength(joint.finger_width, this.units, false);
    this.width.unit.textContent = this.units;
    this.count.input.value = String(joint.finger_count);
    this.count.unit.textContent = "";
    this.note.textContent = joint.problem ?? "";
    this.note.hidden = !joint.problem;
    this.frame.fail(null);
  }

  private commitWidth() {
    const width = parseLength(this.width.input.value, this.units);
    if (width === null) this.frame.fail("Finger width must be a number");
    else this.send("finger", width, null);
  }

  private commitCount() {
    const text = this.count.input.value.trim();
    if (!/^\d+$/.test(text)) this.frame.fail("Fingers must be a whole number");
    else this.send("finger", null, Number(text));
  }

  private send(kind: "finger" | "butt", width: number | null, count: number | null) {
    const joint = this.joint;
    if (joint) void this.frame.run(() => this.actions.set(joint.panels[0], joint.panels[1], kind, width, count));
  }
}
