// The joint card: how two panels are joined where they meet. It is open while
// a joint is picked with the Joint tool.

import type { Fit, JointView, Units } from "./api";
import { CardFrame, numberField, onCommit, staticField } from "./fields";
import { formatLength, parseLength } from "./units";

export interface JointActions {
  /**
   * Set the joint between two panels. A null finger width or count leaves it
   * to the app. Rejects with the reason if refused.
   */
  set(a: number, b: number, kind: "finger" | "butt", fingerWidth: number | null, fingerCount: number | null): Promise<void>;
  /** Give several joints the same settings and fit, as one step. */
  setMany(joints: [number, number][], kind: "finger" | "butt", fingerWidth: number | null, fingerCount: number | null, fit: Fit): Promise<void>;
  /** Choose how tightly a joint goes together. */
  setFit(a: number, b: number, fit: Fit): Promise<void>;
  /** The card was closed, so no joint should stay picked. */
  closed(): void;
}

const FIT_CAPTIONS: Record<Fit, string> = {
  press: "Press fit: tapped together, and stays together without glue.",
  snug: "Snug fit: pushed together by hand, with no play.",
  loose: "Loose fit: drops together easily, for parts that come apart again.",
};

export class JointCard {
  private frame: CardFrame;
  private between = staticField("Joins");
  private length = staticField("Length");
  private kinds = new Map<"finger" | "butt", HTMLButtonElement>();
  private width = numberField("Finger width");
  private count = numberField("Fingers");
  private note = document.createElement("div");
  private spread = document.createElement("div");
  private kindRow = document.createElement("div");
  private lap = document.createElement("div");
  private fits = new Map<Fit, HTMLButtonElement>();
  private fitRow = document.createElement("div");
  private fitCaption = document.createElement("p");
  private joint: JointView | null = null;
  private all: JointView[] = [];
  private units: Units = "mm";

  constructor(host: HTMLElement, private actions: JointActions) {
    this.frame = new CardFrame(host, "Joint settings", actions.closed);
    this.frame.title.textContent = "Joint";

    const kindRow = this.kindRow;
    kindRow.className = "segmented tall";
    kindRow.setAttribute("role", "group");
    kindRow.setAttribute("aria-label", "Kind of joint");
    for (const [kind, label] of [["finger", "Finger"], ["butt", "Butt, glued"]] as const) {
      // The jointed choice is named for the joint in hand when the card is filled.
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
    // How tightly it goes together: the room comes from each material's fit test.
    this.fitRow.className = "segmented tall";
    this.fitRow.setAttribute("role", "group");
    this.fitRow.setAttribute("aria-label", "Fit");
    for (const [fit, label] of [["press", "Press"], ["snug", "Snug"], ["loose", "Loose"]] as const) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.addEventListener("click", () => {
        const joint = this.joint;
        if (joint) void this.frame.run(() => this.actions.setFit(joint.panels[0], joint.panels[1], fit));
      });
      this.fits.set(fit, button);
      this.fitRow.appendChild(button);
    }
    this.fitCaption.className = "card-caption";
    this.frame.body.append(
      this.between.row,
      this.length.row,
      kindRow,
      this.width.row,
      this.count.row,
      this.lap,
      this.fitRow,
      this.fitCaption,
      this.note,
      this.spread,
    );
  }

  /** Show a joint, or close if there is none. `all` is every joint in the design. */
  update(joint: JointView | null, units: Units, all: JointView[]) {
    this.joint = joint;
    this.all = all;
    this.units = units;
    this.frame.setOpen(joint !== null);
    this.fill();
  }

  private fill() {
    const joint = this.joint;
    if (!joint) return;
    this.between.value.textContent = `${joint.names[0]}, ${joint.names[1]}`;
    this.length.value.textContent = formatLength(joint.length, this.units);
    // Panels that cross can only be half-lapped: the one choice is which is slotted from above.
    const crossing = joint.meeting === "cross";
    // A butt joint has nothing cut to fit.
    this.fitRow.hidden = this.fitCaption.hidden = joint.kind === "butt";
    for (const [fit, button] of this.fits) button.setAttribute("aria-pressed", String(fit === joint.fit));
    this.fitCaption.textContent = FIT_CAPTIONS[joint.fit];
    this.kindRow.hidden = crossing;
    this.lap.hidden = !crossing;
    if (crossing) {
      const say = document.createElement("p");
      say.className = "card-caption";
      say.textContent = `Half-lap. ${joint.names[0]} is slotted from above and ${joint.names[1]} from below, so ${joint.names[1]} drops onto ${joint.names[0]}.`;
      const swap = document.createElement("button");
      swap.type = "button";
      swap.className = "card-button";
      swap.textContent = "Swap them";
      swap.addEventListener("click", () => void this.frame.run(() => this.actions.set(joint.panels[1], joint.panels[0], "finger", null, null)));
      this.lap.replaceChildren(say, swap);
      this.width.row.hidden = this.count.row.hidden = this.spread.hidden = true;
      this.note.textContent = joint.problem ?? "";
      this.note.hidden = !joint.problem;
      this.frame.fail(null);
      return;
    }
    // Asked to be jointed, a corner gets fingers and a tee gets tabs through slots.
    const tee = joint.meeting === "tee";
    this.kinds.get("finger")!.textContent = tee ? "Tab and slot" : "Finger";
    for (const [kind, button] of this.kinds) button.setAttribute("aria-pressed", String((kind === "butt") === (joint.kind === "butt")));
    const jointed = joint.kind !== "butt";
    this.width.row.hidden = this.count.row.hidden = !jointed;
    this.width.label.textContent = tee ? "Tab width" : "Finger width";
    this.count.label.textContent = tee ? "Tabs" : "Fingers";
    this.width.input.value = formatLength(joint.finger_width, this.units, false);
    this.width.unit.textContent = this.units;
    // Fingers are counted across both panels; tabs are every second one of those.
    this.count.input.value = String(tee ? (joint.finger_count - 1) / 2 : joint.finger_count);
    this.count.unit.textContent = "";
    this.note.textContent = joint.problem ?? "";
    this.note.hidden = !joint.problem;
    this.fillSpread(joint);
    this.frame.fail(null);
  }

  /** The buttons that give this joint's settings to other joints. */
  private fillSpread(joint: JointView) {
    const caption = document.createElement("p");
    caption.className = "card-caption";
    caption.textContent = "Use these settings for";
    const button = (label: string, others: JointView[]) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "card-button";
      b.textContent = label;
      // A joint made butt only because it could not be cut was still asked for as fingers.
      const kind = joint.problem || joint.kind !== "butt" ? "finger" : "butt";
      const pairs = others.map((j) => j.panels);
      b.addEventListener("click", () => void this.frame.run(() => this.actions.setMany(pairs, kind, joint.asked_width, joint.asked_count, joint.fit)));
      return b;
    };
    const on = (panel: number) => this.all.filter((j) => j.panels.includes(panel));
    this.spread.replaceChildren(
      caption,
      button(`All joints on ${joint.names[0]}`, on(joint.panels[0])),
      button(`All joints on ${joint.names[1]}`, on(joint.panels[1])),
      button("Every joint", this.all),
    );
    this.spread.hidden = this.all.length < 2;
  }

  private commitWidth() {
    const width = parseLength(this.width.input.value, this.units);
    if (width === null) this.frame.fail(`${this.joint?.meeting === "tee" ? "Tab" : "Finger"} width must be a number`);
    else this.send("finger", width, null);
  }

  private commitCount() {
    const text = this.count.input.value.trim();
    const tee = this.joint?.meeting === "tee";
    if (!/^\d+$/.test(text)) this.frame.fail(`${tee ? "Tabs" : "Fingers"} must be a whole number`);
    else this.send("finger", null, tee ? 2 * Number(text) + 1 : Number(text));
  }

  private send(kind: "finger" | "butt", width: number | null, count: number | null) {
    const joint = this.joint;
    if (joint) void this.frame.run(() => this.actions.set(joint.panels[0], joint.panels[1], kind, width, count));
  }
}
