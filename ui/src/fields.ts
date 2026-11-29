// Parts shared by the settings cards.

import { float, grip, type Floating } from "./floating";
import { icon } from "./icons";

/** A labelled box for typing a length, with its unit shown beside it. */
export function numberField(label: string) {
  const row = document.createElement("label");
  row.className = "field";
  const name = document.createElement("span");
  name.className = "field-label";
  name.textContent = label;
  const box = document.createElement("span");
  box.className = "field-box";
  const input = document.createElement("input");
  input.type = "text";
  input.inputMode = "decimal";
  input.autocomplete = "off";
  input.spellcheck = false;
  const unit = document.createElement("span");
  unit.className = "field-unit";
  box.append(input, unit);
  row.append(name, box);
  return { row, input, unit, label: name };
}

/** A labelled box for typing a name. */
export function textField(label: string) {
  const field = numberField(label);
  field.row.classList.add("wide");
  field.input.inputMode = "text";
  field.unit.remove();
  return { row: field.row, input: field.input };
}

/** A labelled list to pick one thing from. */
export function selectField(label: string) {
  const row = document.createElement("label");
  row.className = "field wide";
  const name = document.createElement("span");
  name.className = "field-label";
  name.textContent = label;
  const box = document.createElement("span");
  box.className = "field-box picker";
  const select = document.createElement("select");
  box.append(select);
  box.insertAdjacentHTML("beforeend", icon("chevron", 16));
  row.append(name, box);
  return { row, select };
}

/** Fill a list with these choices and show which is picked. With nothing picked, it shows `none`. */
export function setChoices(select: HTMLSelectElement, choices: { value: string; label: string }[], picked: string | null, none = "") {
  const options = choices.map(({ value, label }) => new Option(label, value));
  if (picked === null) {
    const blank = new Option(none, "");
    blank.disabled = true;
    options.unshift(blank);
  }
  select.replaceChildren(...options);
  select.value = picked ?? "";
}

/** A label with a value that cannot be edited here. */
export function staticField(label: string) {
  const row = document.createElement("div");
  row.className = "field";
  const name = document.createElement("span");
  name.className = "field-label";
  name.textContent = label;
  const value = document.createElement("span");
  value.className = "field-static";
  row.append(name, value);
  return { row, value };
}

/** Commit a field on Enter or on leaving it; Escape puts the old value back. */
export function onCommit(input: HTMLInputElement, commit: () => void, restore: () => void) {
  input.addEventListener("change", commit);
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") input.blur();
    if (e.key === "Escape") {
      restore();
      input.blur();
      e.stopPropagation();
    }
  });
  input.addEventListener("focus", () => input.select());
}

/**
 * The frame of a settings card: a grip to drag it by, a title, a close button
 * and a place for a problem to be shown. Settings cards share one home at the
 * right edge, below the view cube, because only one is open at a time.
 */
export class CardFrame {
  readonly root = document.createElement("section");
  readonly title = document.createElement("h2");
  readonly body = document.createElement("div");
  private problem = document.createElement("div");
  private floating: Floating;

  constructor(host: HTMLElement, label: string, private whenClosed: () => void) {
    this.root.className = "card floating surface";
    this.root.setAttribute("aria-label", label);
    this.root.hidden = true;

    const handle = grip();
    const header = document.createElement("div");
    header.className = "card-header";
    const close = document.createElement("button");
    close.type = "button";
    close.className = "card-close";
    close.setAttribute("aria-label", `Close ${label.toLowerCase()}`);
    close.innerHTML = icon("close", 18);
    close.addEventListener("click", () => this.setOpen(false));
    header.append(this.title, close);

    this.problem.className = "note problem";
    this.problem.setAttribute("role", "alert");
    this.problem.hidden = true;

    this.root.append(handle, header, this.body, this.problem);
    host.appendChild(this.root);
    this.floating = float(host, this.root, handle, "settings-card", (area, self) => ({
      left: area.width - self.width - 12,
      top: 250,
    }));
  }

  get open(): boolean {
    return !this.root.hidden;
  }

  /** Returns whether the card's state changed. */
  setOpen(open: boolean): boolean {
    if (open === this.open) return false;
    this.root.hidden = !open;
    if (open) this.floating.settle();
    else this.whenClosed();
    return true;
  }

  /** Keep the card inside the window after its height has changed. */
  settle() {
    if (this.open) this.floating.settle();
  }

  /** Show why a change was refused, or clear it. */
  fail(message: unknown) {
    this.problem.textContent = message ? String(message) : "";
    this.problem.hidden = !message;
    this.settle();
  }

  /** Make a change, showing the reason in the card if it is refused. */
  async run(change: () => Promise<void>) {
    try {
      await change();
    } catch (reason) {
      this.fail(reason);
    }
  }
}
