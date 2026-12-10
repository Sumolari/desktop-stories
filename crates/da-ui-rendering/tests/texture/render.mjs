// Makes the browser PNGs of tests/texture.rs again (answer 51 of docs/ui-rework/rust-ui-plan.md).
//
// Usage: node render.mjs [path to a chrome-headless-shell or Chromium binary]
// Needs Node 22 or later (built-in WebSocket). It talks to the browser through the DevTools
// protocol, with no npm packages. Each page is drawn on a transparent background and the
// screenshot is written next to this file as `<name>.png`. `chromium-version.txt` keeps the
// version of the browser that made the PNGs.
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const dir = fileURLToPath(new URL(".", import.meta.url));
const bin =
  process.argv[2] ??
  `${process.env.HOME}/Library/Caches/ms-playwright/chromium_headless_shell-1255/chrome-headless-shell-mac-arm64/chrome-headless-shell`;

// [source file, output name, CSS width, CSS height, device pixel ratio]
const pages = [
  ["leather-grain.svg", "leather-grain", 256, 256, 1],
  ["leather-creases.svg", "leather-creases", 256, 256, 1],
  ["leather-mottle.svg", "leather-mottle", 256, 256, 1],
  ["leather-grain.svg", "leather-grain@2x", 256, 256, 2],
  ["leather-mottle.svg", "leather-mottle@2x", 256, 256, 2],
  ["leather.html", "leather", 256, 256, 1],
  ["leather.html", "leather@2x", 256, 256, 2],
  ["raw-fractal.svg", "raw-fractal", 128, 128, 1],
  ["raw-turbulence-stitch.svg", "raw-turbulence-stitch", 128, 128, 1],
];

const profile = mkdtempSync(join(tmpdir(), "da-texture-"));
const chrome = spawn(bin, ["--headless", "--remote-debugging-port=0", "--no-first-run", `--user-data-dir=${profile}`, "about:blank"], {
  stdio: ["ignore", "ignore", "pipe"],
});
const wsUrl = await new Promise((resolve) =>
  chrome.stderr.on("data", (d) => {
    const m = String(d).match(/ws:\/\/\S+/);
    if (m) resolve(m[0]);
  }),
);
const browser = new WebSocket(wsUrl);
await new Promise((r) => browser.addEventListener("open", r));
let id = 0;
const waiting = new Map();
browser.addEventListener("message", (e) => {
  const m = JSON.parse(e.data);
  if (m.id && waiting.has(m.id)) {
    waiting.get(m.id)(m);
    waiting.delete(m.id);
  }
});
const send = (method, params = {}, sessionId) =>
  new Promise((r) => {
    const i = ++id;
    waiting.set(i, r);
    browser.send(JSON.stringify({ id: i, method, params, sessionId }));
  });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const version = await send("Browser.getVersion");
writeFileSync(join(dir, "chromium-version.txt"), `${version.result.product}\n`);

for (const [file, name, width, height, dpr] of pages) {
  const { result: { targetId } } = await send("Target.createTarget", { url: "about:blank" });
  const { result: { sessionId } } = await send("Target.attachToTarget", { targetId, flatten: true });
  const s = (m, p) => send(m, p, sessionId);
  await s("Page.enable");
  await s("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: dpr, mobile: false });
  await s("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
  await s("Page.navigate", { url: pathToFileURL(join(dir, file)).href });
  await sleep(1500);
  const shot = await s("Page.captureScreenshot", { format: "png", fromSurface: true });
  writeFileSync(join(dir, `${name}.png`), Buffer.from(shot.result.data, "base64"));
  console.log(`${name}.png`);
  await send("Target.closeTarget", { targetId });
}
chrome.kill();
await sleep(200);
rmSync(profile, { recursive: true, force: true });
