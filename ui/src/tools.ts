// The tools that work by dragging in the 3D view. A tool turns pointer
// positions into requests to the core and shows what comes back; the sizes and
// shapes are always the core's.

import { api, type Plane, type Snapshot, type Units, type Vec2 } from "./api";
import { formatSize } from "./units";
import type { EdgeRef, ViewTool, Viewport } from "./viewport";

/** What a tool needs from the rest of the app. */
export interface ToolHost {
  viewport: Viewport;
  /** The design as last shown. */
  snapshot(): Snapshot;
  /** Show a new snapshot of the design. */
  show(snapshot: Snapshot): void;
  /** Report a refusal or failure to the user. */
  problem(reason: unknown): void;
  /** Show a size beside the pointer, or hide it with null. */
  tag(text: string | null, e?: PointerEvent): void;
  /** A panel was drawn: select it and go back to selecting. */
  drawn(panel: number): void;
}

/**
 * Sends drag updates to the core one at a time. While one is on its way, only
 * the newest waiting update is kept, so a fast drag never builds up a backlog.
 */
class Stream {
  private busy = false;
  private waiting: (() => Promise<void>) | null = null;

  constructor(private problem: (reason: unknown) => void) {}

  send(job: () => Promise<void>) {
    if (this.busy) {
      this.waiting = job;
      return;
    }
    this.busy = true;
    job()
      .catch(this.problem)
      .finally(() => {
        this.busy = false;
        const next = this.waiting;
        this.waiting = null;
        if (next) this.send(next);
      });
  }
}

/** Positions snap to whole millimeters, or to sixteenths of an inch. */
function snap(point: Vec2, units: Units): Vec2 {
  const step = units === "in" ? 25.4 / 16 : 1;
  return [Math.round(point[0] / step) * step, Math.round(point[1] / step) * step];
}

/** How a new panel sits: flat on the ground, or upright facing the front or the side. */
export type Sits = "flat" | "front" | "side";

/**
 * The plane a new panel is drawn on, through the ground point where the drag
 * began, and that point in the plane's own x and y. These match the core's
 * `Plane::ground`, `facing_front` and `facing_side`.
 */
function planeThrough(ground: Vec2, sits: Sits): { plane: Plane; start: Vec2 } {
  const [x, y] = ground;
  switch (sits) {
    case "flat":
      return { plane: { origin: [0, 0, 0], x_axis: [1, 0, 0], y_axis: [0, 1, 0] }, start: [x, y] };
    case "front":
      return { plane: { origin: [0, y, 0], x_axis: [1, 0, 0], y_axis: [0, 0, 1] }, start: [x, 0] };
    case "side":
      return { plane: { origin: [x, 0, 0], x_axis: [0, 1, 0], y_axis: [0, 0, 1] }, start: [y, 0] };
  }
}

/** Create ▸ Panel: drag out a rectangle, flat on the ground or standing up from it. */
export class PanelTool implements ViewTool {
  cursor = "crosshair";
  /** How the next panel will sit. The choice is kept between panels. */
  sits: Sits = "flat";
  private stream: Stream;
  private plane: Plane | null = null;
  private start: Vec2 | null = null;
  private end: Vec2 | null = null;
  private panel: number | null = null;

  constructor(private host: ToolHost) {
    this.stream = new Stream(host.problem);
  }

  down(e: PointerEvent): boolean {
    const ground = this.host.viewport.groundPoint(e);
    if (!ground) return false;
    const drawing = planeThrough(snap(ground, this.host.snapshot().display_units), this.sits);
    this.plane = drawing.plane;
    this.start = drawing.start;
    this.end = null;
    this.panel = null;
    return true;
  }

  move(e: PointerEvent) {
    if (!this.plane || !this.start) return;
    const point = this.host.viewport.planePoint(e, this.plane);
    if (!point) return;
    const end = snap(point, this.host.snapshot().display_units);
    // An upright panel stands on the ground; it is not drawn down through it.
    if (this.sits !== "flat") end[1] = Math.max(end[1], 0);
    // Wait for a real rectangle before making a panel.
    if (end[0] === this.start[0] || end[1] === this.start[1]) return;
    this.end = end;
    this.stream.send(() => this.drawTo(end, e));
  }

  up(e: PointerEvent) {
    const end = this.end;
    this.stream.send(async () => {
      if (end) await this.drawTo(end, e);
      this.host.tag(null);
      if (this.panel === null) return;
      this.host.show(await api.endStroke());
      this.host.drawn(this.panel);
    });
  }

  cancel() {
    this.plane = this.start = this.end = null;
    this.stream.send(async () => {
      this.host.tag(null);
      if (this.panel !== null) this.host.show(await api.cancelStroke());
      this.panel = null;
    });
  }

  private async drawTo(end: Vec2, e: PointerEvent) {
    const { plane, start } = this;
    if (!plane || !start) return;
    let snapshot: Snapshot;
    if (this.panel === null) {
      snapshot = await api.addPanel(plane, start, end);
      this.panel = snapshot.scene.panels[snapshot.scene.panels.length - 1].id;
    } else {
      snapshot = await api.setPanelRect(this.panel, start, end, true);
    }
    this.host.show(snapshot);
    const drawn = snapshot.scene.panels.find((p) => p.id === this.panel);
    if (drawn) this.host.tag(formatSize(drawn.size, snapshot.display_units), e);
  }
}

/** Modify ▸ Push/pull: drag an edge of a panel to resize it. */
export class PushPullTool implements ViewTool {
  cursor = "default";
  private stream: Stream;
  private grabbed: EdgeRef | null = null;
  private moved = false;

  constructor(private host: ToolHost) {
    this.stream = new Stream(host.problem);
  }

  hover(e: PointerEvent) {
    this.host.viewport.setHotEdge(this.host.viewport.edgeAt(e));
  }

  down(e: PointerEvent): boolean {
    this.grabbed = this.host.viewport.edgeAt(e);
    this.moved = false;
    this.host.viewport.setHotEdge(this.grabbed);
    return this.grabbed !== null;
  }

  move(e: PointerEvent) {
    this.stream.send(() => this.pullTo(e));
  }

  up(e: PointerEvent) {
    this.stream.send(async () => {
      await this.pullTo(e);
      this.host.tag(null);
      if (this.moved) this.host.show(await api.endStroke());
      this.grabbed = null;
      // On touch there is no hover to show the edge, so let go of it.
      if (e.pointerType !== "mouse") this.host.viewport.setHotEdge(null);
    });
  }

  cancel() {
    const moved = this.moved;
    this.grabbed = null;
    this.moved = false;
    this.host.viewport.setHotEdge(null);
    this.stream.send(async () => {
      this.host.tag(null);
      if (moved) this.host.show(await api.cancelStroke());
    });
  }

  private async pullTo(e: PointerEvent) {
    const grabbed = this.grabbed;
    if (!grabbed) return;
    // The edge follows the pointer across the panel's own plane, however it sits.
    const point = this.host.viewport.pointInPanel(e, grabbed.panel);
    if (!point) return;
    const units = this.host.snapshot().display_units;
    const snapshot = await api.movePanelEdge(grabbed.panel, grabbed.edge, snap(point, units), true);
    this.moved = true;
    this.host.show(snapshot);
    const panel = snapshot.scene.panels.find((p) => p.id === grabbed.panel);
    if (panel) this.host.tag(formatSize(panel.size, units), e);
  }
}
