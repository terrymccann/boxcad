// The parts list: every panel in the design by name. A panel can be selected
// here, added to the selection, renamed, or hidden from the 3D view.

import type { PanelView, Snapshot, Units } from "./api";
import { float, grip, type Floating } from "./floating";
import { icon } from "./icons";
import { formatSize } from "./units";

export interface PartsActions {
  /** Select this panel alone. */
  select(id: number): void;
  /** Add this panel to the selection, or take it out. */
  toggle(id: number): void;
  /** Rejects with the reason if refused. */
  rename(id: number, name: string): Promise<void>;
  setHidden(id: number, hidden: boolean): void;
  /** Delete every selected panel. */
  deleteSelected(): Promise<void>;
  /** The card was opened or closed. */
  toggled(open: boolean): void;
}

export class PartsCard {
  private root = document.createElement("section");
  private summary = document.createElement("span");
  private list = document.createElement("ul");
  private remove = document.createElement("button");
  private problem = document.createElement("div");
  private floating: Floating;
  private panels: PanelView[] = [];
  private units: Units = "mm";
  private selection: number[] = [];
  private hidden = new Set<number>();
  private renaming: number | null = null;
  /** A panel just selected, whose row is scrolled into sight. */
  private reveal: number | null = null;

  constructor(host: HTMLElement, private actions: PartsActions) {
    this.root.className = "card parts-card floating surface";
    this.root.setAttribute("aria-label", "Parts");
    this.root.hidden = true;

    const handle = grip();
    const header = document.createElement("div");
    header.className = "card-header";
    const title = document.createElement("h2");
    title.textContent = "Parts";
    this.summary.className = "flat-summary";
    const close = document.createElement("button");
    close.type = "button";
    close.className = "card-close";
    close.setAttribute("aria-label", "Close parts");
    close.innerHTML = icon("close", 18);
    close.addEventListener("click", () => this.setOpen(false));
    header.append(title, this.summary, close);

    this.list.className = "parts-list";
    this.remove.type = "button";
    this.remove.className = "card-button danger";
    this.remove.addEventListener("click", () => void this.actions.deleteSelected().catch((reason) => this.fail(reason)));
    this.problem.className = "note problem";
    this.problem.setAttribute("role", "alert");
    this.problem.hidden = true;
    this.root.append(handle, header, this.list, this.remove, this.problem);
    host.appendChild(this.root);
    // Its home is the bottom-right corner.
    this.floating = float(host, this.root, handle, "parts-card", (area, self) => ({
      left: area.width - self.width - 12,
      top: area.height - self.height - 12,
    }));
  }

  get open(): boolean {
    return !this.root.hidden;
  }

  setOpen(open: boolean) {
    this.root.hidden = !open;
    this.floating.settle();
    this.actions.toggled(open);
  }

  update(snapshot: Snapshot, selection: number[], hidden: Set<number>) {
    this.panels = snapshot.scene.panels;
    this.units = snapshot.display_units;
    const added = selection.find((id) => !this.selection.includes(id));
    this.selection = selection;
    this.hidden = hidden;
    this.reveal = added ?? null;
    if (!this.panels.some((p) => p.id === this.renaming)) this.renaming = null;
    this.draw();
  }

  private fail(reason: unknown) {
    this.problem.textContent = reason ? String(reason) : "";
    this.problem.hidden = !reason;
    this.floating.settle();
  }

  private draw() {
    const count = this.panels.length;
    this.summary.textContent = count === 1 ? "1 panel" : `${count} panels`;
    if (!count) {
      const empty = document.createElement("li");
      empty.className = "parts-empty";
      empty.textContent = "Nothing drawn yet.";
      this.list.replaceChildren(empty);
    } else {
      const rows = this.panels.map((panel) => this.row(panel));
      this.list.replaceChildren(...rows);
      const index = this.panels.findIndex((p) => p.id === this.reveal);
      if (index >= 0 && this.open) rows[index].scrollIntoView({ block: "nearest" });
      this.reveal = null;
    }
    const several = this.selection.length > 1;
    this.remove.hidden = !several;
    this.remove.textContent = `Delete ${this.selection.length} panels`;
    this.fail(null);
  }

  private row(panel: PanelView): HTMLElement {
    const picked = this.selection.includes(panel.id);
    const hidden = this.hidden.has(panel.id);
    const row = document.createElement("li");
    row.className = "part";
    row.classList.toggle("picked", picked);
    row.classList.toggle("is-hidden", hidden);

    // A box to tick adds the panel to the selection, for touch as well as mouse.
    const tick = button("part-tick", picked ? `Take ${panel.name} out of the selection` : `Add ${panel.name} to the selection`, picked ? icon("check", 16) : "");
    tick.setAttribute("aria-pressed", String(picked));
    tick.addEventListener("click", () => this.actions.toggle(panel.id));

    let middle: HTMLElement;
    if (this.renaming === panel.id) {
      const input = document.createElement("input");
      input.type = "text";
      input.className = "part-rename";
      input.value = panel.name;
      input.setAttribute("aria-label", `New name for ${panel.name}`);
      let done = false;
      const finish = (keep: boolean) => {
        if (done) return;
        done = true;
        this.renaming = null;
        const name = input.value.trim();
        if (keep && name && name !== panel.name) {
          this.actions.rename(panel.id, name).catch((reason) => {
            // The old name comes back, with the reason beneath the list.
            this.draw();
            this.fail(reason);
          });
        } else {
          this.draw();
        }
      };
      input.addEventListener("keydown", (e) => {
        e.stopPropagation();
        if (e.key === "Enter") finish(true);
        if (e.key === "Escape") finish(false);
      });
      input.addEventListener("blur", () => finish(true));
      queueMicrotask(() => {
        input.focus();
        input.select();
      });
      middle = input;
    } else {
      const name = button("part-name", `Select ${panel.name}`, "");
      const label = document.createElement("span");
      label.textContent = panel.name;
      const size = document.createElement("span");
      size.className = "part-size";
      size.textContent = formatSize(panel.size, this.units);
      name.append(label, size);
      name.addEventListener("click", (e) => (e.shiftKey ? this.actions.toggle(panel.id) : this.actions.select(panel.id)));
      middle = name;
    }

    const eye = button("part-icon", hidden ? `Show ${panel.name}` : `Hide ${panel.name}`, icon(hidden ? "hidden" : "shown", 18));
    eye.addEventListener("click", () => this.actions.setHidden(panel.id, !hidden));
    const pencil = button("part-icon", `Rename ${panel.name}`, icon("rename", 18));
    pencil.addEventListener("click", () => {
      this.renaming = panel.id;
      this.draw();
    });
    row.append(tick, middle, eye, pencil);
    return row;
  }
}

function button(className: string, label: string, html: string): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = className;
  b.setAttribute("aria-label", label);
  b.innerHTML = html;
  return b;
}
