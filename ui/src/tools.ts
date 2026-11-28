// The tools that work by dragging in the 3D view. A tool turns pointer
// positions into requests to the core and shows what comes back; the sizes and
// shapes are always the core's.

import { api, type Snapshot, type Units, type Vec2 } from "./api";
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

/** Create ▸ Panel: drag out a rectangle on the ground. */
export class PanelTool implements ViewTool {
  cursor = "crosshair";
  private stream: Stream;
  private start: Vec2 | null = null;
  private end: Vec2 | null = null;
  private panel: number | null = null;

  constructor(private host: ToolHost) {
    this.stream = new Stream(host.problem);
  }

  down(e: PointerEvent): boolean {
    const point = this.host.viewport.groundPoint(e);
    if (!point) return false;
    this.start = snap(point, this.host.snapshot().display_units);
    this.end = null;
    this.panel = null;
    return true;
  }

  move(e: PointerEvent) {
    const point = this.host.viewport.groundPoint(e);
    if (!point || !this.start) return;
    const end = snap(point, this.host.snapshot().display_units);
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
    this.start = this.end = null;
    this.stream.send(async () => {
      this.host.tag(null);
      if (this.panel !== null) this.host.show(await api.cancelStroke());
      this.panel = null;
    });
  }

  private async drawTo(end: Vec2, e: PointerEvent) {
    const start = this.start;
    if (!start) return;
    let snapshot: Snapshot;
    if (this.panel === null) {
      snapshot = await api.addPanel(start, end);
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
    const ground = this.host.viewport.groundPoint(e);
    if (!grabbed || !ground) return;
    const units = this.host.snapshot().display_units;
    const to = this.host.viewport.inPanel(grabbed.panel, snap(ground, units));
    if (!to) return;
    const snapshot = await api.movePanelEdge(grabbed.panel, grabbed.edge, to, true);
    this.moved = true;
    this.host.show(snapshot);
    const panel = snapshot.scene.panels.find((p) => p.id === grabbed.panel);
    if (panel) this.host.tag(formatSize(panel.size, units), e);
  }
}
