// The 3D view. It draws what the core describes and handles orbit, pan and
// zoom. Z is up and the ground is the XY plane, as in the core.

import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { LineMaterial } from "three/examples/jsm/lines/LineMaterial.js";
import { LineSegments2 } from "three/examples/jsm/lines/LineSegments2.js";
import { LineSegmentsGeometry } from "three/examples/jsm/lines/LineSegmentsGeometry.js";
import type { PanelView, Plane, Scene, Vec2 } from "./api";
import { Grid } from "./grid";
import { onThemeChange, viewColors } from "./theme";

/** A direction to look from: degrees around the Z axis, and down from straight above. */
export interface ViewAngle {
  around: number;
  fromTop: number;
}

/** The three-quarter view the app opens in: from the front, a little to the right. */
export const HOME_VIEW: ViewAngle = { around: -55, fromTop: 58 };

const TURN_MS = 280;
/** A press that moves less than this many pixels is a click, not a drag. */
const CLICK_SLOP = 5;

/**
 * A plane is too nearly edge-on to point at when the line of sight meets it at
 * less than about five degrees: a small move of the pointer would then be a
 * huge move on the plane.
 */
const EDGE_ON = 0.09;

/** One edge of one panel. */
export interface EdgeRef {
  panel: number;
  edge: number;
}

/**
 * A tool that works in the 3D view. While one is set, a press goes to the tool
 * first; if the tool takes it, the drag belongs to the tool and the view does
 * not orbit.
 */
export interface ViewTool {
  /** The mouse pointer to show over the view. */
  cursor: string;
  /** A press. Return true to take the drag that follows. */
  down(e: PointerEvent): boolean;
  move(e: PointerEvent): void;
  up(e: PointerEvent): void;
  /** The pointer moved with nothing pressed. Mouse only, so nothing may depend on it. */
  hover?(e: PointerEvent): void;
  /** Stop: the drag was abandoned. */
  cancel(): void;
  /** The tool is being put away for another, or for none. */
  leave?(): void;
  /** A press that was let go without moving, when the tool did not take it. */
  click?(e: PointerEvent): void;
}

export class Viewport {
  private renderer = new THREE.WebGLRenderer({ antialias: true });
  private scene = new THREE.Scene();
  private camera = new THREE.PerspectiveCamera(32, 1, 1, 10000);
  private controls: OrbitControls;
  private grid = new Grid();
  private sun = new THREE.DirectionalLight(0xffffff, 2.1);
  private shadowCatcher: THREE.Mesh<THREE.PlaneGeometry, THREE.ShadowMaterial>;
  private panels = new THREE.Group();
  private wood = new THREE.MeshLambertMaterial();
  /** The cut edges of a panel, which are darker than its faces so that joints can be read. */
  private endGrain = new THREE.MeshLambertMaterial();
  private woodEdge = new THREE.LineBasicMaterial();
  private highlight = new LineMaterial({ linewidth: 2.5, depthTest: false, transparent: true });
  private hotLine = new LineMaterial({ linewidth: 5, depthTest: false, transparent: true });
  private marks = new THREE.Group();
  private shown: Scene = { panels: [], joints: [] };
  private jointsShown = false;
  private pickedJoint: [number, number] | null = null;
  private selected: number[] = [];
  private hiddenPanels = new Set<number>();
  /** Everything the core described, including panels hidden from view. */
  private whole: Scene = { panels: [], joints: [] };
  private hotEdge: EdgeRef | null = null;
  private tool: ViewTool | null = null;
  private press: { x: number; y: number; taken: boolean; dragged: boolean } | null = null;
  /** Called when the view is clicked, with the panel under the pointer if any. */
  onClick: (panel: number | null, e: PointerEvent) => void = () => {};
  private bounds = new THREE.Sphere(new THREE.Vector3(100, 60, 0), 120);
  private drawQueued = false;
  private turning = 0;
  private cameraListeners: ((camera: THREE.Camera) => void)[] = [];

  constructor(private host: HTMLElement) {
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    host.appendChild(this.renderer.domElement);

    this.camera.up.set(0, 0, 1);
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    // Mouse: left-drag orbits, right-drag or Shift-drag pans, the wheel zooms.
    // Touch: one finger orbits, two fingers pan and pinch to zoom.
    this.controls.zoomToCursor = true;
    this.controls.minDistance = 5;
    this.controls.maxDistance = 20000;
    this.controls.addEventListener("change", () => this.draw());

    this.scene.add(new THREE.HemisphereLight(0xffffff, 0xc4b094, 1.75));
    this.sun.castShadow = true;
    this.sun.shadow.mapSize.set(2048, 2048);
    this.sun.shadow.radius = 6;
    this.sun.shadow.bias = -0.0005;
    this.scene.add(this.sun, this.sun.target);

    this.shadowCatcher = new THREE.Mesh(
      new THREE.PlaneGeometry(1, 1),
      new THREE.ShadowMaterial({ depthWrite: false, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 }),
    );
    this.shadowCatcher.receiveShadow = true;
    this.shadowCatcher.renderOrder = -1;

    this.marks.renderOrder = 10;
    this.scene.add(this.grid.mesh, this.shadowCatcher, this.panels, this.marks);
    this.listen();

    this.applyTheme();
    onThemeChange(() => this.applyTheme());
    new ResizeObserver(() => this.resize()).observe(host);
    this.resize();
    this.lookFrom(HOME_VIEW, false);
  }

  /** Replace what is drawn with a new description from the core. */
  show(scene: Scene, { frame = false } = {}) {
    for (const child of [...this.panels.children]) {
      this.panels.remove(child);
      child.traverse((part) => (part as Partial<THREE.Mesh>).geometry?.dispose());
    }
    this.whole = scene;
    // What is hidden is not drawn, and cannot be picked or snapped at by hand.
    const seen = (id: number) => !this.hiddenPanels.has(id);
    scene = { panels: scene.panels.filter((p) => seen(p.id)), joints: scene.joints.filter((j) => j.panels.every(seen)) };
    this.shown = scene;
    for (const panel of scene.panels) {
      if (panel.outline.length >= 3) this.panels.add(this.buildPanel(panel));
    }
    this.drawMarks();

    const box = new THREE.Box3().setFromObject(this.panels);
    if (!box.isEmpty()) box.getBoundingSphere(this.bounds);
    this.aimSun();
    if (frame) this.lookFrom(HOME_VIEW, false);
    this.draw();
  }

  /** Turn the view to look from an angle, keeping the whole design in frame. */
  lookFrom(angle: ViewAngle, animate = true) {
    const fit = (this.bounds.radius / Math.sin(THREE.MathUtils.degToRad(this.camera.fov / 2))) * 1.25;
    const from = this.currentAngle();
    const start = { target: this.controls.target.clone(), distance: from.distance, around: from.around, fromTop: from.fromTop };
    // Go the short way round.
    const turn = THREE.MathUtils.euclideanModulo(angle.around - start.around + 180, 360) - 180;
    const began = performance.now();
    const id = ++this.turning;

    const step = (now: number) => {
      if (id !== this.turning) return;
      const t = animate ? Math.min((now - began) / TURN_MS, 1) : 1;
      const k = t * t * (3 - 2 * t);
      const around = THREE.MathUtils.degToRad(start.around + turn * k);
      // Straight up or down has no "which way is up", so stop a hair short.
      const fromTop = THREE.MathUtils.degToRad(
        THREE.MathUtils.clamp(THREE.MathUtils.lerp(start.fromTop, angle.fromTop, k), 0.05, 179.95),
      );
      const distance = THREE.MathUtils.lerp(start.distance, fit, k);
      this.controls.target.lerpVectors(start.target, this.bounds.center, k);
      this.camera.position.set(
        this.controls.target.x + distance * Math.sin(fromTop) * Math.cos(around),
        this.controls.target.y + distance * Math.sin(fromTop) * Math.sin(around),
        this.controls.target.z + distance * Math.cos(fromTop),
      );
      this.controls.update();
      this.draw();
      if (t < 1) requestAnimationFrame(step);
    };
    step(began);
  }

  /** Outline the selected panels. */
  select(panels: number[]) {
    this.selected = panels;
    this.drawMarks();
    this.draw();
  }

  /** Leave these panels out of the view. They are still part of the design and are still cut. */
  setHidden(panels: Set<number>) {
    this.hiddenPanels = new Set(panels);
    this.show(this.whole);
  }

  /** Mark one edge as the one a press would grab, or none. */
  setHotEdge(edge: EdgeRef | null) {
    if (edge?.panel === this.hotEdge?.panel && edge?.edge === this.hotEdge?.edge) return;
    this.hotEdge = edge;
    this.drawMarks();
    this.draw();
  }

  /**
   * Mark every joint so one can be picked, or stop. `picked` is the joint to
   * mark as the one being changed, by its two panels.
   */
  showJoints(on: boolean, picked: [number, number] | null = null) {
    this.jointsShown = on;
    this.pickedJoint = picked;
    this.drawMarks();
    this.draw();
  }

  /** The joint whose line is nearest the pointer on screen, if one is within reach, by its two panels. */
  jointAt(e: PointerEvent): [number, number] | null {
    const reach = e.pointerType === "touch" ? 28 : 16;
    const box = this.renderer.domElement.getBoundingClientRect();
    const pointer = new THREE.Vector2(e.clientX - box.left, e.clientY - box.top);
    const onScreen = (p: [number, number, number]) => {
      const v = new THREE.Vector3(...p).project(this.camera);
      return new THREE.Vector2(((v.x + 1) / 2) * box.width, ((1 - v.y) / 2) * box.height);
    };
    let best: { panels: [number, number]; distance: number } | null = null;
    for (const joint of this.shown.joints) {
      const a = onScreen(joint.line[0]);
      const along = onScreen(joint.line[1]).sub(a);
      const t = THREE.MathUtils.clamp(pointer.clone().sub(a).dot(along) / (along.lengthSq() || 1), 0, 1);
      const distance = a.add(along.multiplyScalar(t)).distanceTo(pointer);
      if (distance <= reach && (!best || distance < best.distance)) best = { panels: joint.panels, distance };
    }
    return best?.panels ?? null;
  }

  /** Hand presses in the view to a tool, or to nothing. */
  setTool(tool: ViewTool | null) {
    if (this.press?.taken) this.tool?.cancel();
    if (this.tool !== tool) this.tool?.leave?.();
    this.press = null;
    this.controls.enabled = true;
    this.tool = tool;
    this.setHotEdge(null);
    this.host.style.cursor = tool?.cursor ?? "";
  }

  /** Whether presses in the view are going to this tool. */
  usingTool(tool: ViewTool): boolean {
    return this.tool === tool;
  }

  /** Where on the ground the pointer is, in millimeters, or null if it is off the ground. */
  groundPoint(e: PointerEvent): Vec2 | null {
    const ray = this.rayAt(e);
    const hit = ray.ray.intersectPlane(new THREE.Plane(new THREE.Vector3(0, 0, 1), 0), new THREE.Vector3());
    return hit && hit.distanceTo(this.camera.position) < this.camera.far ? [hit.x, hit.y] : null;
  }

  /** The panel under the pointer, if any. */
  panelAt(e: PointerEvent): number | null {
    const hit = this.rayAt(e).intersectObjects(this.panels.children, true)[0];
    for (let o: THREE.Object3D | null = hit?.object ?? null; o; o = o.parent) {
      if (typeof o.userData.panelId === "number") return o.userData.panelId;
    }
    return null;
  }

  /** The panel under the pointer and the point on it that the pointer is over, if any. */
  hitAt(e: PointerEvent): { panel: number; point: [number, number, number] } | null {
    const hit = this.rayAt(e).intersectObjects(this.panels.children, true)[0];
    for (let o: THREE.Object3D | null = hit?.object ?? null; o; o = o.parent) {
      if (typeof o.userData.panelId === "number") return { panel: o.userData.panelId, point: hit.point.toArray() };
    }
    return null;
  }

  /** How many millimeters one pixel on screen covers at a point in space. */
  mmPerPixel(point: [number, number, number]): number {
    const distance = this.camera.position.distanceTo(new THREE.Vector3(...point));
    const tall = 2 * distance * Math.tan(THREE.MathUtils.degToRad(this.camera.fov / 2));
    return tall / this.renderer.domElement.clientHeight;
  }

  /**
   * The straight edge nearest the pointer on screen, if one is within reach.
   * Only rectangular panels' edges, which can be pulled, unless `anyOutline`.
   */
  edgeAt(e: PointerEvent, anyOutline = false): EdgeRef | null {
    const reach = e.pointerType === "touch" ? 28 : 14;
    const box = this.renderer.domElement.getBoundingClientRect();
    const pointer = new THREE.Vector2(e.clientX - box.left, e.clientY - box.top);
    const onScreen = (p: THREE.Vector3) => {
      const v = p.clone().project(this.camera);
      return new THREE.Vector2(((v.x + 1) / 2) * box.width, ((1 - v.y) / 2) * box.height);
    };
    let best: { ref: EdgeRef; distance: number } | null = null;
    for (const panel of this.shown.panels) {
      if (!panel.rectangular && !anyOutline) continue;
      for (const edge of panel.edges) {
        // Measure to the edge's top line, which is the one facing the viewer.
        const a = onScreen(inSpace(panel, edge.from, panel.thickness));
        const b = onScreen(inSpace(panel, edge.to, panel.thickness));
        const along = b.clone().sub(a);
        const t = THREE.MathUtils.clamp(pointer.clone().sub(a).dot(along) / (along.lengthSq() || 1), 0, 1);
        const distance = a.add(along.multiplyScalar(t)).distanceTo(pointer);
        if (distance <= reach && (!best || distance < best.distance)) {
          best = { ref: { panel: panel.id, edge: edge.id }, distance };
        }
      }
    }
    return best?.ref ?? null;
  }

  /**
   * Where on a plane the pointer is, in the plane's own x and y, or null if
   * the plane is seen too nearly edge-on to point at.
   */
  planePoint(e: PointerEvent, plane: Plane): Vec2 | null {
    const origin = new THREE.Vector3(...plane.origin);
    const x = new THREE.Vector3(...plane.x_axis);
    const y = new THREE.Vector3(...plane.y_axis);
    const normal = x.clone().cross(y);
    const ray = this.rayAt(e).ray;
    if (Math.abs(ray.direction.dot(normal)) < EDGE_ON) return null;
    const hit = ray.intersectPlane(new THREE.Plane().setFromNormalAndCoplanarPoint(normal, origin), new THREE.Vector3());
    if (!hit || hit.distanceTo(this.camera.position) >= this.camera.far) return null;
    const d = hit.sub(origin);
    return [d.dot(x), d.dot(y)];
  }

  /**
   * The upright plane through a point that faces the viewer most squarely: the
   * one to drag across when pulling something straight up or down.
   */
  uprightPlaneThrough(point: [number, number, number]): Plane {
    const toward = this.camera.getWorldDirection(new THREE.Vector3());
    return Math.abs(toward.y) >= Math.abs(toward.x)
      ? { origin: [0, point[1], 0], x_axis: [1, 0, 0], y_axis: [0, 0, 1] }
      : { origin: [point[0], 0, 0], x_axis: [0, 1, 0], y_axis: [0, 0, 1] };
  }

  /** Where on a panel's own plane the pointer is, in the panel's x and y. */
  pointInPanel(e: PointerEvent, panel: number): Vec2 | null {
    const p = this.shown.panels.find((v) => v.id === panel);
    return p ? this.planePoint(e, p) : null;
  }

  private rayAt(e: PointerEvent): THREE.Raycaster {
    const box = this.renderer.domElement.getBoundingClientRect();
    const ray = new THREE.Raycaster();
    ray.setFromCamera(
      new THREE.Vector2(((e.clientX - box.left) / box.width) * 2 - 1, 1 - ((e.clientY - box.top) / box.height) * 2),
      this.camera,
    );
    return ray;
  }

  /**
   * Presses reach here before the orbit controls. A tool may take the drag;
   * otherwise the view orbits as usual, and a press that never moves is a click.
   */
  private listen() {
    const canvas = this.renderer.domElement;
    this.host.addEventListener(
      "pointerdown",
      (e) => {
        if (e.button !== 0 || !e.isPrimary) return;
        const taken = this.tool?.down(e) ?? false;
        this.press = { x: e.clientX, y: e.clientY, taken, dragged: false };
        if (taken) {
          this.controls.enabled = false;
          canvas.setPointerCapture(e.pointerId);
        }
      },
      true,
    );
    this.host.addEventListener("pointermove", (e) => {
      if (!e.isPrimary) return;
      const press = this.press;
      if (!press) {
        this.tool?.hover?.(e);
        return;
      }
      if (Math.hypot(e.clientX - press.x, e.clientY - press.y) > CLICK_SLOP) press.dragged = true;
      if (press.taken) this.tool?.move(e);
    });
    const release = (e: PointerEvent, finished: boolean) => {
      const press = this.press;
      if (!press || !e.isPrimary) return;
      this.press = null;
      if (press.taken) {
        this.controls.enabled = true;
        if (finished) this.tool?.up(e);
        else this.tool?.cancel();
      } else if (finished && !press.dragged) {
        if (this.tool?.click) this.tool.click(e);
        else this.onClick(this.panelAt(e), e);
      }
    };
    this.host.addEventListener("pointerup", (e) => release(e, true));
    this.host.addEventListener("pointercancel", (e) => release(e, false));
  }

  /** Give up the drag a tool has taken. Returns whether there was one. */
  cancelDrag(): boolean {
    if (!this.press?.taken) return false;
    this.press = null;
    this.controls.enabled = true;
    this.tool?.cancel();
    return true;
  }

  /** Redraw the selection outline and the hot edge. */
  private drawMarks() {
    for (const child of [...this.marks.children]) {
      this.marks.remove(child);
      (child as LineSegments2).geometry.dispose();
    }
    for (const selected of this.panels.children.filter((g) => this.selected.includes(g.userData.panelId))) {
      const edges = selected.children.find((c): c is THREE.LineSegments => c instanceof THREE.LineSegments);
      if (!edges) continue;
      const outline = new LineSegments2(
        new LineSegmentsGeometry().setPositions(edges.geometry.getAttribute("position").array as Float32Array),
        this.highlight,
      );
      outline.matrix.copy(selected.matrix);
      outline.matrixAutoUpdate = false;
      outline.renderOrder = 10;
      this.marks.add(outline);
    }

    if (this.jointsShown) {
      const same = (panels: [number, number]) =>
        this.pickedJoint !== null && panels[0] === this.pickedJoint[0] && panels[1] === this.pickedJoint[1];
      for (const picked of [false, true]) {
        const lines = this.shown.joints.filter((j) => same(j.panels) === picked).flatMap((j) => [...j.line[0], ...j.line[1]]);
        if (!lines.length) continue;
        const mark = new LineSegments2(new LineSegmentsGeometry().setPositions(lines), picked ? this.hotLine : this.highlight);
        mark.renderOrder = picked ? 11 : 10;
        this.marks.add(mark);
      }
    }

    const panel = this.shown.panels.find((p) => p.id === this.hotEdge?.panel);
    const edge = panel?.edges.find((e) => e.id === this.hotEdge?.edge);
    if (panel && edge) {
      // The face of the panel along this edge: its top and bottom lines and both ends.
      const [a, b] = [inSpace(panel, edge.from, 0), inSpace(panel, edge.to, 0)];
      const [c, d] = [inSpace(panel, edge.from, panel.thickness), inSpace(panel, edge.to, panel.thickness)];
      const face = new LineSegments2(
        new LineSegmentsGeometry().setPositions([a, b, c, d, a, c, b, d].flatMap((v) => v.toArray())),
        this.hotLine,
      );
      face.renderOrder = 11;
      this.marks.add(face);
    }
  }

  /** Be told whenever the camera moves, and once straight away. */
  onCameraChange(listener: (camera: THREE.Camera) => void) {
    this.cameraListeners.push(listener);
    listener(this.camera);
  }

  private currentAngle() {
    const offset = this.camera.position.clone().sub(this.controls.target);
    const distance = offset.length() || 1;
    return {
      distance,
      around: THREE.MathUtils.radToDeg(Math.atan2(offset.y, offset.x)),
      fromTop: THREE.MathUtils.radToDeg(Math.acos(THREE.MathUtils.clamp(offset.z / distance, -1, 1))),
    };
  }

  /** A panel as the core describes it: its outline, extruded to its thickness. */
  private buildPanel(panel: PanelView): THREE.Object3D {
    const shape = new THREE.Shape(panel.outline.map(([x, y]) => new THREE.Vector2(x, y)));
    for (const hole of panel.holes) {
      // A slot often starts at exactly the height of a tab on the panel's edge,
      // and filling a shape whose hole lines up with its outline that exactly
      // goes wrong. Drawing each hole a thousandth of a millimeter small
      // avoids it. This is for display only: the cut paths are the core's.
      const middle = hole.reduce((sum, [x, y]) => [sum[0] + x / hole.length, sum[1] + y / hole.length], [0, 0]);
      const inward = (v: number, m: number) => v + Math.sign(m - v) * 1e-3;
      shape.holes.push(new THREE.Path(hole.map(([x, y]) => new THREE.Vector2(inward(x, middle[0]), inward(y, middle[1])))));
    }
    const solid = new THREE.ExtrudeGeometry(shape, { depth: panel.thickness, bevelEnabled: false });

    // An extruded shape's faces come first and its cut edges second.
    const body = new THREE.Mesh(solid, [this.wood, this.endGrain]);
    body.castShadow = true;
    const edges = new THREE.LineSegments(new THREE.EdgesGeometry(solid, 20), this.woodEdge);

    const group = new THREE.Group();
    group.name = panel.name;
    group.userData.panelId = panel.id;
    group.add(body, edges);
    // The outline's x, y and thickness direction, placed in space.
    group.matrix
      .makeBasis(
        new THREE.Vector3(...panel.x_axis),
        new THREE.Vector3(...panel.y_axis),
        new THREE.Vector3(...panel.normal),
      )
      .setPosition(...panel.origin);
    group.matrixAutoUpdate = false;
    group.updateMatrixWorld(true);
    return group;
  }

  /** Point the light at the design and size its shadow to cover it. */
  private aimSun() {
    const { center, radius } = this.bounds;
    const reach = radius * 1.5;
    this.sun.target.position.copy(center);
    this.sun.position.set(center.x - radius * 1.2, center.y - radius * 1.6, center.z + radius * 3.2);
    const frustum = this.sun.shadow.camera;
    frustum.left = frustum.bottom = -reach;
    frustum.right = frustum.top = reach;
    frustum.near = radius * 0.1;
    frustum.far = radius * 8;
    frustum.updateProjectionMatrix();
    this.shadowCatcher.position.set(center.x, center.y, 0);
    this.shadowCatcher.scale.set(reach * 4, reach * 4, 1);
  }

  private applyTheme() {
    const colors = viewColors();
    this.renderer.setClearColor(colors.workArea);
    this.grid.setColors(colors.gridMinor, colors.gridMajor);
    this.wood.color.copy(colors.wood);
    this.endGrain.color.copy(colors.wood).multiplyScalar(0.72);
    this.woodEdge.color.copy(colors.woodEdge);
    this.highlight.color.copy(colors.selection);
    this.hotLine.color.copy(colors.selection);
    this.shadowCatcher.material.opacity = colors.groundShadow;
    this.draw();
  }

  private resize() {
    const { clientWidth: width, clientHeight: height } = this.host;
    if (!width || !height) return;
    this.renderer.setSize(width, height);
    this.highlight.resolution.set(width, height);
    this.hotLine.resolution.set(width, height);
    this.camera.aspect = width / height;
    this.camera.updateProjectionMatrix();
    this.draw();
  }

  /** Draw on the next frame. The view only redraws when something changed. */
  private draw() {
    if (this.drawQueued) return;
    this.drawQueued = true;
    requestAnimationFrame(() => {
      this.drawQueued = false;
      const distance = this.camera.position.distanceTo(this.controls.target);
      this.camera.near = Math.max(distance / 200, 0.1);
      this.camera.far = distance * 200 + this.bounds.radius * 4;
      this.camera.updateProjectionMatrix();
      this.grid.follow(this.controls.target, this.camera.far * 2);
      this.renderer.render(this.scene, this.camera);
      for (const listener of this.cameraListeners) listener(this.camera);
    });
  }
}

/** A point given in a panel's own x and y, lifted `height` through its thickness, in space. */
function inSpace(panel: PanelView, point: Vec2, height: number): THREE.Vector3 {
  return new THREE.Vector3(...panel.origin)
    .addScaledVector(new THREE.Vector3(...panel.x_axis), point[0])
    .addScaledVector(new THREE.Vector3(...panel.y_axis), point[1])
    .addScaledVector(new THREE.Vector3(...panel.normal), height);
}
