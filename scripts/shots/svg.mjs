// Draw an exported SVG as a PNG, cropped to its paths, to look at a cut file.
//   node scripts/shots/svg.mjs sheet.svg sheet.png
import fs from "node:fs";
import { launch } from "./lib.mjs";

const [input, output] = process.argv.slice(2);
if (!input || !output) {
  console.error("usage: node scripts/shots/svg.mjs IN.svg OUT.png");
  process.exit(1);
}
const svg = fs.readFileSync(input, "utf8").replace(/<\?xml[^>]*>/, "");
const browser = await launch();
const page = await browser.newPage({ viewport: { width: 1200, height: 800 } });
await page.setContent(`<body style="margin:0;background:#fff"><div id="w" style="padding:20px;display:inline-block">${svg}</div></body>`);
await page.evaluate(() => {
  const s = document.querySelector("svg");
  const shapes = [...s.querySelectorAll("path,polygon,polyline")];
  let [x1, y1, x2, y2] = [1e9, 1e9, -1e9, -1e9];
  for (const el of shapes) {
    const b = el.getBBox();
    [x1, y1, x2, y2] = [Math.min(x1, b.x), Math.min(y1, b.y), Math.max(x2, b.x + b.width), Math.max(y2, b.y + b.height)];
  }
  s.setAttribute("viewBox", `${x1 - 4} ${y1 - 4} ${x2 - x1 + 8} ${y2 - y1 + 8}`);
  s.setAttribute("width", 1100);
  s.setAttribute("height", (1100 * (y2 - y1 + 8)) / (x2 - x1 + 8));
  for (const el of shapes) el.setAttribute("stroke-width", "0.3");
});
await (await page.$("#w")).screenshot({ path: output });
await browser.close();
console.log("wrote", output);
