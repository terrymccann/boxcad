// An example check: build a divided box through the core, then drive the
// interface and take a screenshot. Copy it for each step's own check.
//   node scripts/shots/example.mjs            (with both servers running; see README.md)
import { ask, camera, launch, open } from "./lib.mjs";

// Build through the core's requests, exactly as the interface would.
await ask({ command: "add_box", args: { a: [0, 0], b: [200, 120], height: 60 } });
await ask({ command: "end_stroke" });
let design = await ask({ command: "snapshot" });
const left = design.scene.panels.find((p) => p.name === "Left wall").id;
await ask({ command: "add_divider", args: { from: left, point: [3, 60, 30] } });
await ask({ command: "end_stroke" });

const browser = await launch();
const page = await open(browser);
// The box is 200 × 120 × 60 with a corner at the origin.
const onScreen = camera([100, 60, 30], 0.5 * Math.hypot(200, 120, 60));

// Tap the divider in the 3D view, then read what the interface says about it.
await page.mouse.click(...onScreen([100, 60, 30]));
await page.waitForTimeout(300);
console.log("readout:", await page.readout());

// Open the parts list and look at the result.
await page.getByRole("button", { name: "Parts", exact: true }).click();
await page.waitForTimeout(300);
design = await ask({ command: "snapshot" });
console.log("panels:", design.scene.panels.map((p) => p.name).join(", "));
console.log("joints with a problem:", design.scene.joints.filter((j) => j.problem).length);
await page.screenshot({ path: "example.png" });
await browser.close();
