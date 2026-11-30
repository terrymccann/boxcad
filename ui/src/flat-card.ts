// The flat parts card: every part as it will be cut, on its sheet, updated as
// the design changes. The cut paths are the core's; this only draws them.

import type { FlatSheet, Snapshot, Units } from "./api";
import { float, grip, type Floating } from "./floating";
import { icon } from "./icons";
import { formatLength } from "./units";

const SVG = "http://www.w3.org/2000/svg";

export class FlatCard {
  private root = document.createElement("section");
  private summary = document.createElement("span");
  private sheets = document.createElement("div");
  private kerf = document.createElement("p");
  private notes = document.createElement("div");
  private floating: Floating;

  constructor(host: HTMLElement, private whenToggled: (open: boolean) => void) {
    this.root.className = "card flat-card floating surface";
    this.root.setAttribute("aria-label", "Flat parts");

    const handle = grip();
    const header = document.createElement("div");
    header.className = "card-header";
    const title = document.createElement("h2");
    title.textContent = "Flat parts";
    this.summary.className = "flat-summary";
    const close = document.createElement("button");
    close.type = "button";
    close.className = "card-close";
    close.setAttribute("aria-label", "Close flat parts");
    close.innerHTML = icon("close", 18);
    close.addEventListener("click", () => this.setOpen(false));
    header.append(title, this.summary, close);

    this.sheets.className = "flat-sheets";
    this.kerf.className = "flat-kerf";
    this.notes.className = "flat-notes";
    this.root.append(handle, header, this.sheets, this.kerf, this.notes);
    host.appendChild(this.root);
    // Its home is the bottom-left corner.
    this.floating = float(host, this.root, handle, "flat-card", (area, self) => ({
      left: 12,
      top: area.height - self.height - 12,
    }));
    this.root.hidden = recall() === false;
  }

  get open(): boolean {
    return !this.root.hidden;
  }

  setOpen(open: boolean) {
    this.root.hidden = !open;
    remember(open);
    this.floating.settle();
    this.whenToggled(open);
  }

  update(snapshot: Snapshot) {
    const { sheets, warnings } = snapshot.flat;
    const parts = sheets.reduce((n, s) => n + s.parts.length, 0);
    this.summary.textContent = sheets.length
      ? `${count(sheets.length, "sheet")}, ${count(parts, "part")}`
      : "";

    if (sheets.length) {
      this.sheets.replaceChildren(...sheets.map((s, i) => drawSheet(s, i, sheets.length, snapshot.display_units)));
    } else {
      const empty = document.createElement("p");
      empty.className = "flat-empty";
      empty.textContent = "Draw a panel and it appears here, ready to cut.";
      this.sheets.replaceChildren(empty);
    }

    // Say how the paths were prepared, so the kerf in use is never a surprise.
    const kerfs = [...new Set(sheets.map((s) => formatLength(s.kerf, snapshot.display_units)))];
    this.kerf.textContent = kerfs.length
      ? `Cut paths are already adjusted for a ${kerfs.join(" and ")} kerf. Leave kerf offset off in your laser software, or it is applied twice.`
      : "";
    this.kerf.hidden = !kerfs.length;

    this.notes.replaceChildren(
      ...warnings.map((warning) => {
        const note = document.createElement("div");
        note.className = "note problem";
        note.textContent = warning;
        return note;
      }),
    );
    // Its height may have changed, and its home is measured from the bottom.
    this.floating.settle();
  }
}

/** One sheet as a small drawing: the sheet's edge and every cut path, to scale. */
function drawSheet(sheet: FlatSheet, index: number, total: number, units: Units): HTMLElement {
  const figure = document.createElement("figure");
  figure.className = "flat-sheet";

  // An oversized part runs past the sheet, so the drawing grows to show all of it.
  const reach = sheet.parts.flatMap((p) => p.cuts.flat());
  const width = Math.max(sheet.width, ...reach.map((p) => p[0] + 3));
  const height = Math.max(sheet.length, ...reach.map((p) => p[1] + 3));

  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", `Sheet ${index + 1}: ${sheet.parts.map((p) => p.name).join(", ")}`);

  const edge = document.createElementNS(SVG, "rect");
  edge.setAttribute("x", "0");
  edge.setAttribute("y", String(height - sheet.length));
  edge.setAttribute("width", String(sheet.width));
  edge.setAttribute("height", String(sheet.length));
  edge.setAttribute("fill", "#3a2f22");
  edge.setAttribute("stroke", "#8f6f45");
  edge.setAttribute("vector-effect", "non-scaling-stroke");
  svg.appendChild(edge);

  for (const part of sheet.parts) {
    const path = document.createElementNS(SVG, "path");
    // Sheet coordinates have y up; the drawing has y down.
    const d = part.cuts.map((cut) => cut.map(([x, y], i) => `${i ? "L" : "M"}${x} ${height - y}`).join("") + "Z");
    path.setAttribute("d", d.join(""));
    path.setAttribute("fill", "#ecd2a6");
    path.setAttribute("fill-rule", "evenodd");
    path.setAttribute("stroke", "#ff0000");
    path.setAttribute("stroke-width", "1.25");
    path.setAttribute("vector-effect", "non-scaling-stroke");
    svg.appendChild(path);
  }

  const caption = document.createElement("figcaption");
  const size = `${formatLength(sheet.width, units, false)} × ${formatLength(sheet.length, units)}`;
  const which = total > 1 ? `Sheet ${index + 1} of ${total}: ` : "";
  // Says whose size it is: the material's sheet, or the part of one the laser's bed reaches.
  const stock = `${formatLength(sheet.stock.width, units, false)} × ${formatLength(sheet.stock.length, units)}`;
  caption.textContent = sheet.bed_limited
    ? `${which}${sheet.material}, ${size}: what the laser bed reaches of a ${stock} sheet`
    : `${which}${sheet.material} sheet, ${size}`;
  figure.append(svg, caption);
  return figure;
}

function count(n: number, noun: string): string {
  return `${n} ${noun}${n === 1 ? "" : "s"}`;
}

// Whether the card was left open is a convenience, so a browser that refuses
// storage just forgets it.
function recall(): boolean | null {
  try {
    const saved = localStorage.getItem("boxcad.flat-card.open");
    return saved === null ? null : saved === "true";
  } catch {
    return null;
  }
}

function remember(open: boolean) {
  try {
    localStorage.setItem("boxcad.flat-card.open", String(open));
  } catch {
    // Not remembered; nothing else depends on it.
  }
}
