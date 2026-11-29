// The card shown while the Divider tool is in use: how far a new divider reaches.

import { CardFrame } from "./fields";

const CHOICES: { far: boolean; label: string; note: string }[] = [
  { far: false, label: "Next panel", note: "Stops at the first panel it meets, and is tabbed into it." },
  { far: true, label: "All the way", note: "Reaches the far wall and crosses any dividers between, with half-lap joints." },
];

export class DividerToolCard {
  private frame: CardFrame;
  private buttons = new Map<boolean, HTMLButtonElement>();
  private note = document.createElement("p");

  /** `chosen` is told each choice; `closed` is told when the card is closed by hand. */
  constructor(host: HTMLElement, private chosen: (far: boolean) => void, closed: () => void) {
    this.frame = new CardFrame(host, "Divider tool settings", closed);
    this.frame.title.textContent = "New divider";
    const row = document.createElement("div");
    row.className = "segmented tall";
    row.setAttribute("role", "group");
    row.setAttribute("aria-label", "How far the divider reaches");
    for (const { far, label } of CHOICES) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.addEventListener("click", () => {
        this.show(far);
        this.chosen(far);
      });
      this.buttons.set(far, button);
      row.appendChild(button);
    }
    this.note.className = "card-caption";
    this.frame.body.append(row, this.note);
    this.show(false);
  }

  /** Open or close the card, showing the tool's current choice. */
  setOpen(open: boolean, far = false) {
    if (open) this.show(far);
    this.frame.setOpen(open);
  }

  private show(far: boolean) {
    for (const [each, button] of this.buttons) button.setAttribute("aria-pressed", String(each === far));
    this.note.textContent = CHOICES.find((c) => c.far === far)!.note;
  }
}
