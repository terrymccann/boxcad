// The card shown while the Panel tool is in use: how the next panel will sit.

import { CardFrame } from "./fields";
import type { Sits } from "./tools";

const CHOICES: { sits: Sits; label: string; note: string }[] = [
  { sits: "flat", label: "Flat", note: "Lies flat on the ground." },
  { sits: "front", label: "Front", note: "Stands upright, facing the front." },
  { sits: "side", label: "Side", note: "Stands upright, facing the side." },
];

export class PanelToolCard {
  private frame: CardFrame;
  private buttons = new Map<Sits, HTMLButtonElement>();
  private note = document.createElement("p");

  /** `chosen` is told each choice; `closed` is told when the card is closed by hand. */
  constructor(host: HTMLElement, private chosen: (sits: Sits) => void, closed: () => void) {
    this.frame = new CardFrame(host, "Panel tool settings", closed);
    this.frame.title.textContent = "New panel";

    const row = document.createElement("div");
    row.className = "segmented tall";
    row.setAttribute("role", "group");
    row.setAttribute("aria-label", "How the panel sits");
    for (const { sits, label } of CHOICES) {
      const button = document.createElement("button");
      button.type = "button";
      button.textContent = label;
      button.addEventListener("click", () => this.choose(sits));
      this.buttons.set(sits, button);
      row.appendChild(button);
    }
    this.note.className = "card-caption";
    this.frame.body.append(row, this.note);
    this.show("flat");
  }

  get open(): boolean {
    return this.frame.open;
  }

  /** Open or close the card, showing the tool's current choice. */
  setOpen(open: boolean, sits: Sits = "flat") {
    if (open) this.show(sits);
    this.frame.setOpen(open);
  }

  private choose(sits: Sits) {
    this.show(sits);
    this.chosen(sits);
  }

  private show(sits: Sits) {
    for (const [each, button] of this.buttons) button.setAttribute("aria-pressed", String(each === sits));
    this.note.textContent = CHOICES.find((c) => c.sits === sits)!.note;
  }
}
