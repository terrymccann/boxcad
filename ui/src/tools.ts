// The tools that work by dragging in the 3D view. A tool turns pointer
// positions into requests to the core and shows what comes back; the sizes and
// shapes are always the core's.

import { api, type Plane, type PolygonSize, type Snap, type Snapshot, type Units, type Vec2, type Vec3 } from "./api";
import { formatLength, formatSize } from "./units";
import type { EdgeRef, ViewTool, Viewport } from "./viewport";

/** What a tool needs from the rest of the app. */
export interface ToolHost {
  viewport: Viewport;
  /** The design as last shown. */
  snapshot(): Snapshot;
  /** Every selected panel. */
  selection(): number[];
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

  /** With `floor` set this is Create ▸ Floor: always flat, and the panel is named as a floor. */
  constructor(private host: ToolHost, private floor = false) {
    this.stream = new Stream(host.problem);
  }

  down(e: PointerEvent): boolean {
    const ground = this.host.viewport.groundPoint(e);
    if (!ground) return false;
    if (this.floor) this.sits = "flat";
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
      snapshot = this.floor ? await api.addFloor(start, end) : await api.addPanel(plane, start, end);
      this.panel = snapshot.scene.panels[snapshot.scene.panels.length - 1].id;
    } else {
      snapshot = await api.setPanelRect(this.panel, start, end, true);
    }
    this.host.show(snapshot);
    const drawn = snapshot.scene.panels.find((p) => p.id === this.panel);
    if (drawn) this.host.tag(formatSize(drawn.size, snapshot.display_units), e);
  }
}

/** A box being drawn: its outside corners on the ground and its box height. */
export interface BoxShape {
  a: Vec2;
  b: Vec2;
  height: number;
}

/**
 * Create ▸ Box: drag out the outside of the box on the ground, then drag the
 * box up or down to set its height, or type its size. The box stays open to
 * change, as one undo step, until the tool is finished or put away.
 */
export class BoxTool implements ViewTool {
  cursor = "crosshair";
  /** Told whenever the box being drawn changes, and with null when there is none. */
  onChange: (shape: BoxShape | null) => void = () => {};
  /** The height a new box starts at: the last one used. */
  private height = 60;
  private stream: Stream;
  private box: { panels: number[]; shape: BoxShape } | null = null;
  private drag: { kind: "outside"; start: Vec2 } | { kind: "height"; plane: Plane; from: number; before: BoxShape } | null = null;

  constructor(private host: ToolHost) {
    this.stream = new Stream(host.problem);
  }

  /** The box being drawn, if there is one. */
  get shape(): BoxShape | null {
    return this.box?.shape ?? null;
  }

  down(e: PointerEvent): boolean {
    const view = this.host.viewport;
    if (this.box) {
      // Only a press on the box itself changes it; anywhere else turns the view.
      const pressed = view.panelAt(e);
      if (pressed === null || !this.box.panels.includes(pressed)) return false;
      const { a, b } = this.box.shape;
      const plane = view.uprightPlaneThrough([(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, 0]);
      const from = view.planePoint(e, plane);
      if (!from) return false;
      // The height changes by as far as the pointer travels up or down from here.
      this.drag = { kind: "height", plane, from: from[1], before: this.box.shape };
      return true;
    }
    const ground = view.groundPoint(e);
    if (!ground) return false;
    this.drag = { kind: "outside", start: snap(ground, this.units()) };
    return true;
  }

  move(e: PointerEvent) {
    const drag = this.drag;
    if (!drag) return;
    const view = this.host.viewport;
    if (drag.kind === "outside") {
      const ground = view.groundPoint(e);
      if (!ground) return;
      const end = snap(ground, this.units());
      // Wait until the box is big enough for its material before making it.
      const least = 2 * this.thickness();
      if (Math.abs(end[0] - drag.start[0]) <= least || Math.abs(end[1] - drag.start[1]) <= least) return;
      const shape = { a: drag.start, b: end, height: Math.max(this.height, this.thickness() + 1) };
      this.stream.send(() => this.reshape(shape, e));
    } else {
      const point = view.planePoint(e, drag.plane);
      if (!point || !this.box) return;
      const pulled = drag.before.height + point[1] - drag.from;
      const height = Math.max(snap([0, pulled], this.units())[1], Math.ceil(this.thickness() + 1));
      const shape = { ...this.box.shape, height };
      this.stream.send(() => this.reshape(shape, e));
    }
  }

  up() {
    this.drag = null;
    this.stream.send(async () => this.host.tag(null));
  }

  cancel() {
    const drag = this.drag;
    this.drag = null;
    this.stream.send(async () => {
      this.host.tag(null);
      if (!this.box) return;
      if (drag?.kind === "height") {
        await this.reshape(drag.before);
      } else {
        this.host.show(await api.cancelStroke());
        this.forget();
      }
    });
  }

  /** Give the box an exact size, keeping its lowest corner where it is. Rejects with the reason if refused. */
  async setSize(width: number, length: number, height: number) {
    if (!this.box) return;
    const { a, b } = this.box.shape;
    const corner: Vec2 = [Math.min(a[0], b[0]), Math.min(a[1], b[1])];
    await this.reshape({ a: corner, b: [corner[0] + width, corner[1] + length], height });
  }

  /** Finish the box: it is one undo step, and the next drag starts another. */
  finish() {
    if (!this.box) return;
    this.height = this.box.shape.height;
    this.forget();
    this.stream.send(async () => this.host.show(await api.endStroke()));
  }

  leave() {
    this.drag = null;
    this.host.tag(null);
    this.finish();
  }

  /** The design changed some other way: if the box is gone, as after Undo, let go of it. */
  sync(snapshot: Snapshot) {
    if (this.box && !this.box.panels.every((id) => snapshot.scene.panels.some((p) => p.id === id))) this.forget();
  }

  private forget() {
    this.box = null;
    this.onChange(null);
  }

  private async reshape(shape: BoxShape, e?: PointerEvent) {
    let snapshot: Snapshot;
    if (this.box) {
      snapshot = await api.setBox(this.box.panels, shape.a, shape.b, shape.height);
      this.box.shape = shape;
    } else {
      snapshot = await api.addBox(shape.a, shape.b, shape.height);
      // The box's five panels are the newest in the design.
      this.box = { panels: snapshot.scene.panels.slice(-5).map((p) => p.id), shape };
    }
    this.host.show(snapshot);
    this.onChange(shape);
    if (e) this.host.tag(formatSize(sizeOf(shape), snapshot.display_units), e);
  }

  private units(): Units {
    return this.host.snapshot().display_units;
  }

  private thickness(): number {
    return this.host.snapshot().materials[0]?.thickness ?? 0;
  }
}

/** A box's outside size: box width, box length and box height. */
export function sizeOf(shape: BoxShape): [number, number, number] {
  return [Math.abs(shape.b[0] - shape.a[0]), Math.abs(shape.b[1] - shape.a[1]), shape.height];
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
    this.host.viewport.setHotEdge(this.floorEdgeUnder(this.host.viewport.edgeAt(e)));
  }

  /**
   * The foot of a wall that stands on a floor lies along the floor's own
   * edge and cannot move by itself, so grabbing it grabs the floor's edge.
   */
  private floorEdgeUnder(edge: EdgeRef | null): EdgeRef | null {
    const wall = edge && this.host.snapshot().scene.panels.find((p) => p.id === edge.panel);
    const grabbed = wall?.edges.find((each) => each.id === edge!.edge);
    if (!wall?.stands_on || !grabbed) return edge;
    const lowest = Math.min(...wall.edges.map((each) => Math.min(each.from[1], each.to[1])));
    const isFoot = grabbed.from[1] === lowest && grabbed.to[1] === lowest;
    // Only a rectangular floor's edge can be pulled. On any other, the foot
    // stays the wall's own, and pulling it is refused with the reason.
    const floor = this.host.snapshot().scene.panels.find((p) => p.id === wall.stands_on!.panel);
    return isFoot && floor?.rectangular ? { panel: wall.stands_on.panel, edge: wall.stands_on.edge } : edge;
  }

  down(e: PointerEvent): boolean {
    this.grabbed = this.floorEdgeUnder(this.host.viewport.edgeAt(e));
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

/** Joints ▸ Joint: click where two panels meet to change how they are joined. */
export class JointTool implements ViewTool {
  cursor = "default";
  /** Told which joint was clicked, by its two panels, or null for a click on none. */
  onPick: (panels: [number, number] | null) => void = () => {};

  constructor(private host: ToolHost) {}

  /** A press never becomes a drag: the view turns as usual. */
  down(): boolean {
    return false;
  }

  move() {}
  up() {}
  cancel() {}

  click(e: PointerEvent) {
    this.onPick(this.host.viewport.jointAt(e));
  }
}

/** A panel being moved: which one, and how far it has gone since it was picked up. */
export interface Moving {
  panel: number;
  /** The panel's name, or how many panels move together. */
  name: string;
  /** How many panels move together. */
  count: number;
  by: Vec3;
}

/** A snap in a few words, such as "Against Left wall". */
export function describeSnap(snap: Snap): string {
  if (snap.alignment === "even") return `${snap.name} of the way across`;
  const words = { touching: "Against", flush: "Level with", centered: "Centered on", inset: "One thickness in from" };
  // A divider centered in its space is centered on nothing with a name.
  return snap.name ? `${words[snap.alignment]} ${snap.name}` : "Centered";
}

/** How near, in pixels, a dragged panel must come to something to snap to it. */
const SNAP_REACH = 9;

/**
 * Modify ▸ Move and Modify ▸ Copy: drag a panel across the ground, or type
 * how far it should go. Copy leaves the panel where it is and drags a copy
 * off it. The moves made on one panel are a single undo step, which stays
 * open to typed corrections until another panel is picked or the tool is put away.
 */
export class MoveTool implements ViewTool {
  cursor = "default";
  /** Told whenever the panel being moved changes, and with null when there is none. */
  onChange: (moving: Moving | null) => void = () => {};
  private stream: Stream;
  /** The panel being moved, where it was when picked, and how far it has gone. */
  private target: { panel: number; group: number[]; start: Vec3; by: Vec3; changed: boolean } | null = null;
  private drag: { source: number; plane: Plane; grab: Vec2; at: Vec3; before: Vec3; copied: boolean } | null = null;

  constructor(private host: ToolHost, private copies: boolean) {
    this.stream = new Stream(host.problem);
  }

  /** The panel being moved, if there is one. */
  get moving(): Moving | null {
    const t = this.target;
    const view = t && this.host.snapshot().scene.panels.find((p) => p.id === t.panel);
    const name = t && t.group.length > 1 ? `${t.group.length} panels` : view?.name;
    return t && view && name ? { panel: t.panel, name, count: t.group.length, by: t.by } : null;
  }

  down(e: PointerEvent): boolean {
    const view = this.host.viewport;
    const hit = view.hitAt(e);
    if (!hit) return false;
    // The panel slides level with the ground, at the height it was grabbed.
    const plane: Plane = { origin: [0, 0, hit.point[2]], x_axis: [1, 0, 0], y_axis: [0, 1, 0] };
    const grab = view.planePoint(e, plane);
    if (!grab) return false;
    // Picking up a different panel, or pulling off another copy, finishes the last move.
    if (this.copies || this.target?.panel !== hit.panel) {
      this.finish();
      if (!this.copies) this.pick(hit.panel, this.groupWith(hit.panel));
    }
    this.drag = { source: hit.panel, plane, grab, at: hit.point, before: this.target?.by ?? [0, 0, 0], copied: false };
    return true;
  }

  move(e: PointerEvent) {
    const drag = this.drag;
    const point = drag && this.host.viewport.planePoint(e, drag.plane);
    if (!drag || !point) return;
    const slid = snap([point[0] - drag.grab[0], point[1] - drag.grab[1]], this.units());
    if (this.copies && !this.target && slid[0] === 0 && slid[1] === 0) return;
    const reach = SNAP_REACH * this.host.viewport.mmPerPixel(drag.at);
    this.stream.send(async () => {
      if (this.copies && !this.target) {
        // The copy is made only once the drag has gone somewhere.
        const made = await api.copyPanel(drag.source);
        this.host.show(made);
        this.pick(made.scene.panels[made.scene.panels.length - 1].id);
        drag.copied = true;
      }
      await this.moveTo([drag.before[0] + slid[0], drag.before[1] + slid[1], drag.before[2]], reach, e);
    });
  }

  up() {
    this.drag = null;
    this.stream.send(async () => this.host.tag(null));
  }

  cancel() {
    const drag = this.drag;
    this.drag = null;
    this.stream.send(async () => {
      this.host.tag(null);
      if (!drag || !this.target) return;
      if (drag.copied) {
        this.host.show(await api.cancelStroke());
        this.forget();
      } else {
        await this.moveTo(drag.before, null);
      }
    });
  }

  /** Put the panel an exact distance from where it was picked up. Rejects with the reason if refused. */
  async setBy(by: Vec3) {
    if (this.target) await this.moveTo(by, null);
  }

  /** Finish the move: it is one undo step, and the next is another. */
  finish() {
    const changed = this.target?.changed;
    this.forget();
    if (changed) this.stream.send(async () => this.host.show(await api.endStroke()));
  }

  leave() {
    this.drag = null;
    this.host.tag(null);
    this.finish();
  }

  /** The design changed some other way: if the panel is gone, as after Undo, let go of it. */
  sync(snapshot: Snapshot) {
    if (this.target && !snapshot.scene.panels.some((p) => p.id === this.target!.panel)) this.forget();
  }

  /**
   * The panels that move with a pressed one: the whole selection, if the
   * pressed panel is part of several selected and is free to move itself.
   * The pressed panel comes first.
   */
  private groupWith(panel: number): number[] {
    const selection = this.host.selection();
    const view = this.host.snapshot().scene.panels.find((p) => p.id === panel);
    const free = view && !view.stands_on && !view.divides;
    if (!free || selection.length < 2 || !selection.includes(panel)) return [panel];
    return [panel, ...selection.filter((id) => id !== panel)];
  }

  private pick(panel: number, group: number[] = [panel]) {
    const view = this.host.snapshot().scene.panels.find((p) => p.id === panel);
    if (!view) return;
    this.target = { panel, group, start: view.origin, by: [0, 0, 0], changed: false };
    this.onChange(this.moving);
  }

  private forget() {
    if (!this.target) return;
    this.target = null;
    this.onChange(null);
  }

  /** Move the panel to `by` from where it was picked up, snapping if given a reach. */
  private async moveTo(by: Vec3, reach: number | null, e?: PointerEvent) {
    const target = this.target;
    const now = target && this.host.snapshot().scene.panels.find((p) => p.id === target.panel);
    if (!target || !now) return;
    const step = [0, 1, 2].map((k) => target.start[k] + by[k] - now.origin[k]) as Vec3;
    const snapshot =
      target.group.length > 1 ? await api.movePanels(target.group, step, reach) : await api.movePanel(target.panel, step, reach);
    const moved = snapshot.scene.panels.find((p) => p.id === target.panel);
    if (!moved) return;
    // Where it ended up is the core's answer: a snap may have nudged it.
    target.by = [0, 1, 2].map((k) => round(moved.origin[k] - target.start[k])) as Vec3;
    target.changed = true;
    this.host.show(snapshot);
    this.onChange(this.moving);
    if (e) {
      const units = snapshot.display_units;
      const went = `Right ${formatLength(target.by[0], units, false)}, back ${formatLength(target.by[1], units)}`;
      this.host.tag([went, ...snapshot.snaps.map(describeSnap)].join(" · "), e);
    }
  }

  private units(): Units {
    return this.host.snapshot().display_units;
  }
}

/** Clear the dust that adding and subtracting leaves on a length. */
function round(mm: number): number {
  return Math.round(mm * 1e6) / 1e6;
}

/** A polygon box being drawn: how many sides, and its outside sizes in millimeters. */
export interface PolygonBoxShape {
  sides: number;
  sideLength: number;
  width: number;
  length: number;
  height: number;
}

/**
 * Create ▸ Polygon box: press where the middle of the box goes and drag
 * outward for its size, then drag the box up or down for its height. The box
 * stays open to change, as one undo step, until the tool is finished or put
 * away.
 */
export class PolygonBoxTool implements ViewTool {
  cursor = "crosshair";
  /** Told whenever the box being drawn changes, and with null when there is none. */
  onChange: (shape: PolygonBoxShape | null) => void = () => {};
  /** How many sides a new box has, and the height it starts at: the last ones used. */
  sides = 6;
  private height = 60;
  private stream: Stream;
  private box: { floor: number; panels: number[]; height: number } | null = null;
  private drag: { kind: "outside"; center: Vec2 } | { kind: "height"; plane: Plane; from: number; before: number } | null = null;

  constructor(private host: ToolHost) {
    this.stream = new Stream(host.problem);
  }

  /** The box being drawn, if there is one. */
  get shape(): PolygonBoxShape | null {
    const polygon = this.polygon();
    return polygon && this.box
      ? { sides: polygon.sides, sideLength: polygon.side_length, width: polygon.box_width, length: polygon.box_length, height: this.box.height }
      : null;
  }

  down(e: PointerEvent): boolean {
    const view = this.host.viewport;
    const polygon = this.polygon();
    if (this.box && polygon) {
      // Only a press on the box itself changes it; anywhere else turns the view.
      const pressed = view.panelAt(e);
      if (pressed === null || !this.box.panels.includes(pressed)) return false;
      const plane = view.uprightPlaneThrough([polygon.center[0], polygon.center[1], 0]);
      const from = view.planePoint(e, plane);
      if (!from) return false;
      // The height changes by as far as the pointer travels up or down from here.
      this.drag = { kind: "height", plane, from: from[1], before: this.box.height };
      return true;
    }
    const ground = view.groundPoint(e);
    if (!ground) return false;
    this.drag = { kind: "outside", center: snap(ground, this.units()) };
    return true;
  }

  move(e: PointerEvent) {
    const drag = this.drag;
    if (!drag) return;
    const view = this.host.viewport;
    if (drag.kind === "outside") {
      const ground = view.groundPoint(e);
      if (!ground) return;
      // The pointer is a corner's distance from the middle.
      const radius = snap([Math.hypot(ground[0] - drag.center[0], ground[1] - drag.center[1]), 0], this.units())[0];
      // Wait until the box is big enough for its material before making it.
      if (radius <= 6 * this.thickness()) return;
      this.stream.send(() => this.reshape({ center: drag.center, size: { radius } }, e));
    } else {
      const point = view.planePoint(e, drag.plane);
      if (!point || !this.box) return;
      const pulled = drag.before + point[1] - drag.from;
      const height = Math.max(snap([0, pulled], this.units())[1], Math.ceil(this.thickness() + 1));
      this.stream.send(() => this.reshape({ height }, e));
    }
  }

  up() {
    this.drag = null;
    this.stream.send(async () => this.host.tag(null));
  }

  cancel() {
    const drag = this.drag;
    this.drag = null;
    this.stream.send(async () => {
      this.host.tag(null);
      if (!this.box) return;
      if (drag?.kind === "height") {
        await this.reshape({ height: drag.before });
      } else {
        this.host.show(await api.cancelStroke());
        this.forget();
      }
    });
  }

  /** Give the box one exact outside size; the others follow. Rejects with the reason if refused. */
  async setSize(size: PolygonSize) {
    if (this.box) await this.reshape({ size });
  }

  /** Give the box an exact box height. Rejects with the reason if refused. */
  async setHeight(height: number) {
    if (this.box) await this.reshape({ height });
  }

  /**
   * Change how many sides the box has. A box being drawn is drawn again with
   * that many, as big across its corners and where it was. Rejects with the
   * reason if refused.
   */
  async setSides(sides: number) {
    // A refusal is the plain reason, as the core's are.
    if (!Number.isInteger(sides) || sides < 3 || sides > 12) throw "A polygon box has from 3 to 12 sides";
    const polygon = this.polygon();
    if (!this.box || !polygon) {
      this.sides = sides;
      this.onChange(null);
      return;
    }
    if (sides === polygon.sides) return;
    const { center, radius } = polygon;
    const height = this.box.height;
    this.host.show(await api.cancelStroke());
    this.box = null;
    this.sides = sides;
    try {
      await this.reshape({ center, size: { radius }, height });
    } catch (reason) {
      // The old box is gone and the new one was refused: there is none.
      this.onChange(null);
      throw reason;
    }
  }

  /** Finish the box: it is one undo step, and the next drag starts another. */
  finish() {
    if (!this.box) return;
    this.height = this.box.height;
    this.forget();
    this.stream.send(async () => this.host.show(await api.endStroke()));
  }

  leave() {
    this.drag = null;
    this.host.tag(null);
    this.finish();
  }

  /** The design changed some other way: if the box is gone, as after Undo, let go of it. */
  sync(snapshot: Snapshot) {
    if (this.box && !this.box.panels.every((id) => snapshot.scene.panels.some((p) => p.id === id))) this.forget();
  }

  private forget() {
    this.box = null;
    this.onChange(null);
  }

  /** What the core says the floor of the box being drawn is. */
  private polygon() {
    const floor = this.box && this.host.snapshot().scene.panels.find((p) => p.id === this.box!.floor);
    return floor?.polygon ?? null;
  }

  private async reshape(change: { center?: Vec2; size?: PolygonSize; height?: number }, e?: PointerEvent) {
    let snapshot: Snapshot;
    if (this.box) {
      snapshot = await api.setPolygonBox(this.box.floor, change, true);
      if (change.height !== undefined) this.box.height = change.height;
    } else {
      if (!change.center || !change.size) return;
      const before = new Set(this.host.snapshot().scene.panels.map((p) => p.id));
      const height = Math.max(change.height ?? this.height, this.thickness() + 1);
      snapshot = await api.addPolygonBox(change.center, this.sides, change.size, height);
      // The floor is the first of the new panels, then its walls.
      const panels = snapshot.scene.panels.filter((p) => !before.has(p.id)).map((p) => p.id);
      this.box = { floor: panels[0], panels, height };
    }
    this.host.show(snapshot);
    const shape = this.shape;
    this.onChange(shape);
    if (e && shape) {
      const units = snapshot.display_units;
      this.host.tag(`Side ${formatLength(shape.sideLength, units)} · ${formatSize([shape.width, shape.length, shape.height], units)}`, e);
    }
  }

  private units(): Units {
    return this.host.snapshot().display_units;
  }

  private thickness(): number {
    return this.host.snapshot().materials[0]?.thickness ?? 0;
  }
}

/**
 * Create ▸ Walls: press a floor to raise a wall on every edge that has none,
 * or press one of its edges for a single wall, and drag up for the height.
 * The walls stay open to change, as one undo step, until the tool is finished
 * or put away.
 */
export class WallsTool implements ViewTool {
  cursor = "default";
  /** Told the box height of the walls being raised, and null when there are none. */
  onChange: (height: number | null) => void = () => {};
  /** The box height new walls start at: the last one used. */
  private start = 60;
  private stream: Stream;
  private raised: { walls: number[]; height: number } | null = null;
  private drag: { floor: number; edges: number[]; plane: Plane; from: number; made: boolean } | null = null;

  constructor(private host: ToolHost) {
    this.stream = new Stream(host.problem);
  }

  /** The box height of the walls being raised, if there are any. */
  get height(): number | null {
    return this.raised?.height ?? null;
  }

  hover(e: PointerEvent) {
    const edge = this.host.viewport.edgeAt(e, true);
    this.host.viewport.setHotEdge(edge && this.floorAt(edge.panel) ? edge : null);
  }

  down(e: PointerEvent): boolean {
    const view = this.host.viewport;
    const hit = view.hitAt(e);
    const floor = hit && this.floorAt(hit.panel);
    if (!hit || !floor) return false;
    // Near one of its edges means that edge alone; anywhere else means all of them.
    const edge = view.edgeAt(e, true);
    const edges = edge?.panel === floor.id ? [edge.edge] : floor.edges.map((each) => each.id);
    const plane = view.uprightPlaneThrough(hit.point);
    const from = view.planePoint(e, plane);
    if (!from) return false;
    this.finish();
    this.drag = { floor: floor.id, edges, plane, from: from[1], made: false };
    return true;
  }

  move(e: PointerEvent) {
    const drag = this.drag;
    const point = drag && this.host.viewport.planePoint(e, drag.plane);
    if (!drag || !point) return;
    const pulled = snap([0, this.start + point[1] - drag.from], this.units())[1];
    const height = Math.max(pulled, Math.ceil(this.thickness() + 1));
    this.stream.send(() => this.raise(drag, height, e));
  }

  up(e: PointerEvent) {
    const drag = this.drag;
    this.drag = null;
    this.stream.send(async () => {
      // A press that never moved raises walls at the last height used.
      if (drag && !drag.made) await this.raise(drag, this.start);
      this.host.tag(null);
      if (e.pointerType !== "mouse") this.host.viewport.setHotEdge(null);
    });
  }

  cancel() {
    const drag = this.drag;
    this.drag = null;
    this.stream.send(async () => {
      this.host.tag(null);
      if (!drag?.made) return;
      this.host.show(await api.cancelStroke());
      this.forget();
    });
  }

  /** Give the walls an exact box height. Rejects with the reason if refused. */
  async setHeight(height: number) {
    if (!this.raised) return;
    this.host.show(await api.setWallsHeight(this.raised.walls, height));
    this.raised.height = height;
    this.onChange(height);
  }

  /** Finish the walls: they are one undo step, and the next press starts another. */
  finish() {
    if (!this.raised) return;
    this.start = this.raised.height;
    this.forget();
    this.stream.send(async () => this.host.show(await api.endStroke()));
  }

  leave() {
    this.drag = null;
    this.host.tag(null);
    this.host.viewport.setHotEdge(null);
    this.finish();
  }

  /** The design changed some other way: if the walls are gone, as after Undo, let go of them. */
  sync(snapshot: Snapshot) {
    if (this.raised && !this.raised.walls.every((id) => snapshot.scene.panels.some((p) => p.id === id))) this.forget();
  }

  private forget() {
    if (!this.raised) return;
    this.raised = null;
    this.onChange(null);
  }

  private async raise(drag: { floor: number; edges: number[]; made: boolean }, height: number, e?: PointerEvent) {
    let snapshot: Snapshot;
    if (!drag.made) {
      const before = new Set(this.host.snapshot().scene.panels.map((p) => p.id));
      snapshot = await api.addWalls(drag.floor, drag.edges, height);
      drag.made = true;
      this.raised = { walls: snapshot.scene.panels.filter((p) => !before.has(p.id)).map((p) => p.id), height };
    } else if (this.raised) {
      snapshot = await api.setWallsHeight(this.raised.walls, height);
      this.raised.height = height;
    } else {
      return;
    }
    this.host.show(snapshot);
    this.onChange(height);
    if (e) this.host.tag(`Box height ${formatLength(height, snapshot.display_units)}`, e);
  }

  /** A panel that walls can stand on: one lying level, whatever its outline. */
  private floorAt(panel: number) {
    const view = this.host.snapshot().scene.panels.find((p) => p.id === panel);
    return view && Math.abs(view.normal[2]) > 0.99 ? view : null;
  }

  private units(): Units {
    return this.host.snapshot().display_units;
  }

  private thickness(): number {
    return this.host.snapshot().materials[0]?.thickness ?? 0;
  }
}

/** Which end of its space a divider's distance is measured from, in words. */
export function dividerEnd(across: number): string {
  return across === 1 ? "from the front" : "from the left";
}

/**
 * Create ▸ Divider: press a wall and a divider stands there, reaching across
 * to the wall facing it. Keep dragging to slide it along. Each divider is one
 * undo step, and the tool stays in hand for the next.
 */
export class DividerTool implements ViewTool {
  cursor = "crosshair";
  /** Whether a new divider reaches all the way to the far wall, crossing any dividers between. */
  far = false;
  private stream: Stream;
  private drag: { plane: Plane; at: Vec3; divider: number | null } | null = null;

  constructor(private host: ToolHost) {
    this.stream = new Stream(host.problem);
  }

  down(e: PointerEvent): boolean {
    const view = this.host.viewport;
    const hit = view.hitAt(e);
    const wall = hit && this.host.snapshot().scene.panels.find((p) => p.id === hit.panel);
    // Only a panel standing upright can have a divider stood against it.
    if (!hit || !wall || Math.abs(wall.normal[2]) > 0.5) return false;
    const drag = { plane: { origin: [0, 0, hit.point[2]], x_axis: [1, 0, 0], y_axis: [0, 1, 0] } as Plane, at: hit.point, divider: null as number | null };
    this.drag = drag;
    this.stream.send(async () => {
      const made = await api.addDivider(hit.panel, hit.point, this.far);
      drag.divider = made.scene.panels[made.scene.panels.length - 1].id;
      this.host.show(made);
      this.tell(made, drag.divider, e);
    });
    return true;
  }

  move(e: PointerEvent) {
    const drag = this.drag;
    const point = drag && this.host.viewport.planePoint(e, drag.plane);
    if (!drag || !point) return;
    const reach = SNAP_REACH * this.host.viewport.mmPerPixel(drag.at);
    this.stream.send(async () => {
      const divider = drag.divider;
      const now = this.host.snapshot().scene.panels.find((p) => p.id === divider);
      if (divider === null || !now?.divides) return;
      const at = snap(point, this.host.snapshot().display_units)[now.divides.across];
      const snapshot = await api.setDividerAt(divider, at, reach);
      this.host.show(snapshot);
      this.tell(snapshot, divider, e);
    });
  }

  up() {
    const drag = this.drag;
    this.drag = null;
    this.stream.send(async () => {
      this.host.tag(null);
      if (drag?.divider != null) this.host.show(await api.endStroke());
    });
  }

  cancel() {
    const drag = this.drag;
    this.drag = null;
    this.stream.send(async () => {
      this.host.tag(null);
      if (drag?.divider != null) this.host.show(await api.cancelStroke());
    });
  }

  /** Say beside the pointer where the divider is, and what it snapped to. */
  private tell(snapshot: Snapshot, divider: number, e: PointerEvent) {
    const place = snapshot.scene.panels.find((p) => p.id === divider)?.divides;
    if (!place) return;
    const where = `${formatLength(place.distance, snapshot.display_units)} ${dividerEnd(place.across)}`;
    this.host.tag([where, ...snapshot.snaps.map(describeSnap)].join(" · "), e);
  }
}
