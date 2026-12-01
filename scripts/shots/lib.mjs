// Helpers for driving the interface in a headless browser, with the real core
// behind it. See README.md in this folder for how to start the two servers.
//
// Playwright and Chrome are not project dependencies: they are whatever the
// machine running the check has. Point at them with PLAYWRIGHT and CHROME if
// they are not where a Claude cloud session keeps them.
const playwright = process.env.PLAYWRIGHT ?? "/opt/npm-tools/node_modules/playwright/index.mjs";
export const { chromium } = await import(playwright);

/** The window every check runs in. */
export const W = 1440, H = 900;

/** Send one request straight to the core, as the interface does: ask({ command: "add_box", args: {...} }). */
export const ask = (body) =>
  fetch("http://127.0.0.1:4175/request", { method: "POST", body: JSON.stringify(body) }).then((r) => r.json());

/** Start Chrome with software rendering, which the 3D view needs where there is no GPU. */
export const launch = () =>
  chromium.launch({
    executablePath: process.env.CHROME ?? "/usr/bin/google-chrome",
    args: ["--use-gl=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
  });

/**
 * Where a point of the model lands on screen in the view a design opens in.
 * `center` and `radius` are the middle and half the diagonal of everything in
 * the design, in millimeters; the answer maps [x, y, z] to window pixels.
 * It mirrors the home view in ui/src/viewport.ts: if that changes, so must this.
 */
export function camera(center, radius) {
  const half = (16 * Math.PI) / 180;
  const d = (radius / Math.sin(half)) * 1.25, a = (-55 * Math.PI) / 180, t = (58 * Math.PI) / 180;
  const eye = [center[0] + d * Math.sin(t) * Math.cos(a), center[1] + d * Math.sin(t) * Math.sin(a), center[2] + d * Math.cos(t)];
  const sub = (u, v) => u.map((x, i) => x - v[i]);
  const dot = (u, v) => u.reduce((s, x, i) => s + x * v[i], 0);
  const cross = (u, v) => [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
  const norm = (u) => { const l = Math.hypot(...u); return u.map((x) => x / l); };
  const forward = norm(sub(center, eye)), right = norm(cross(forward, [0, 0, 1])), up = cross(right, forward);
  return (point) => {
    const v = sub(point, eye), z = dot(v, forward), k = 1 / Math.tan(half);
    return [(((dot(v, right) / z) * k) / (W / H) + 1) / 2 * W, ((1 - (dot(v, up) / z) * k) / 2) * H];
  };
}

/**
 * Open the app in a new page. The page gets three helpers:
 *   page.tool("Create", "Box")        choose a tool from its group in the tool bar
 *   page.dragTo([x, y], [x, y], hold) drag slowly, as a hand does; `hold` runs before letting go
 *   page.readout()                    the text of the pill at the bottom
 */
export async function open(browser, scheme = "light") {
  const page = await browser.newPage({ viewport: { width: W, height: H }, colorScheme: scheme });
  page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
  page.on("console", (m) => { if (m.type() === "error" && !m.text().includes("404")) console.log("CONSOLE ERROR", m.text()); });
  await page.goto("http://localhost:4174/");
  await page.waitForTimeout(1500);
  page.tool = async (group, name) => {
    if (!(await page.getByRole("button", { name, exact: true }).isVisible())) {
      await page.getByRole("button", { name: group, exact: true }).click();
      await page.waitForTimeout(150);
    }
    await page.getByRole("button", { name, exact: true }).click();
    await page.waitForTimeout(200);
  };
  page.dragTo = async (from, to, hold) => {
    await page.mouse.move(...from);
    await page.mouse.down();
    for (let i = 1; i <= 10; i++) {
      await page.mouse.move(from[0] + ((to[0] - from[0]) * i) / 10, from[1] + ((to[1] - from[1]) * i) / 10);
      await page.waitForTimeout(70);
    }
    await page.waitForTimeout(300);
    if (hold) await hold();
    await page.mouse.up();
    await page.waitForTimeout(600);
  };
  page.readout = async () => (await page.locator(".readout-pill").innerText()).replace(/\s+/g, " ");
  return page;
}
