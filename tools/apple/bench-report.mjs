// The summary of the iOS benchmark (tools/apple/bench-ios.sh): reads the report of the app
// (bench-<label>.json) and the Instruments recording (<label>.trace) of each run in a folder,
// and prints a Markdown table. Run it outside the development shell (xcrun must use Xcode).
//
// Usage: node tools/apple/bench-report.mjs FOLDER

import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const folder = process.argv[2];
if (!folder) {
  console.error("usage: node tools/apple/bench-report.mjs FOLDER");
  process.exit(2);
}
/** The process of the app in the recordings: the name of its executable or its title. */
const APP = /^(DeskAdv|Aventuras de Despacho|Desktop Stories)\b/;

/** The rows of one table of a recording: one array of cells for each row. A cell is
 * `{ text, fmt }`; xctrace gives a repeated value as a `ref` to the `id` of its first use. */
function table(trace, schema) {
  const xml = execFileSync(
    "/usr/bin/xcrun",
    [
      "xctrace", "export", "--input", trace,
      "--xpath", `/trace-toc/run[@number="1"]/data/table[@schema="${schema}"]`,
    ],
    { encoding: "utf8", maxBuffer: 1 << 30, stdio: ["ignore", "pipe", "ignore"] },
  );
  const columns = [...xml.matchAll(/<col><mnemonic>([^<]+)<\/mnemonic>/g)].map((m) => m[1]);
  const byId = new Map();
  const rows = [];
  for (const [, body] of xml.matchAll(/<row>([\s\S]*?)<\/row>/g)) {
    const cells = [];
    let at = 0;
    while (at < body.length) {
      const start = body.indexOf("<", at);
      if (start < 0) break;
      const head = /^<([\w-]+)([^>]*?)(\/?)>/.exec(body.slice(start));
      if (!head) break;
      const [whole, name, attributes, empty] = head;
      let end = start + whole.length;
      let inner = "";
      if (!empty) {
        const close = body.indexOf(`</${name}>`, end);
        inner = body.slice(end, close);
        end = close + name.length + 3;
      }
      const id = /\bid="(\d+)"/.exec(attributes)?.[1];
      const ref = /\bref="(\d+)"/.exec(attributes)?.[1];
      const fmt = /\bfmt="([^"]*)"/.exec(attributes)?.[1] ?? "";
      let cell = { text: inner.replace(/<[^>]*>/g, ""), fmt };
      if (ref) cell = byId.get(ref) ?? { text: "", fmt: "" };
      else if (id) byId.set(id, cell);
      if (name !== "sentinel") cells.push(cell);
      at = end;
    }
    rows.push(Object.fromEntries(columns.map((column, index) => [column, cells[index]])));
  }
  return rows;
}

const number = (cell) => Number(cell?.text ?? 0);
/** The mean of `value` over rows, weighted by their duration (in ns). */
function weighted(rows, value) {
  let sum = 0;
  let time = 0;
  for (const row of rows) {
    const duration = number(row.duration);
    sum += value(row) * duration;
    time += duration;
  }
  return time > 0 ? sum / time : 0;
}
const mean = (values) => (values.length ? values.reduce((a, b) => a + b, 0) / values.length : 0);
const round = (value, digits = 1) => Number(value.toFixed(digits));

function traceSummary(trace) {
  const impact = table(trace, "ProcessSubsystemPowerImpact").filter((row) =>
    APP.test(row["process-name"]?.text ?? row.process?.fmt ?? ""),
  );
  const power = table(trace, "SystemPowerLevel");
  const cpu = table(trace, "ProcessCPUUsage").filter((row) => APP.test(row.process?.fmt ?? ""));
  const charging = table(trace, "DeviceChargingState");
  const chargingSeconds = charging.reduce((sum, row) => sum + number(row.duration), 0) / 1e9;
  return {
    cpuImpact: weighted(impact, (row) => number(row["cpu-impact"])),
    gpuImpact: weighted(impact, (row) => number(row["gpu-impact"])),
    displayImpact: weighted(impact, (row) => number(row["display-impact"])),
    systemPercentPerHour: weighted(power, (row) => number(row["power-usage"])),
    brightness: mean(power.map((row) => number(row["display-brightness"]))),
    cpuPercent: mean(cpu.map((row) => number(row["cpu-usage"]))),
    chargingSeconds,
  };
}

function reportSummary(report) {
  const seeds = report.seeds;
  return {
    fps: mean(seeds.map((seed) => seed.fps)),
    low1: mean(seeds.map((seed) => seed.low1_fps)),
    p95: mean(seeds.map((seed) => seed.interval_ms.p95)),
    work: mean(seeds.map((seed) => seed.work_ms.mean)),
    cpu: mean(seeds.map((seed) => seed.cpu_percent.mean)),
    memory: Math.max(...seeds.map((seed) => seed.memory_mb.max)),
    thermal: Math.max(...seeds.map((seed) => seed.thermal_max)),
    battery: [seeds[0]?.battery.start, seeds.at(-1)?.battery.end],
    gameModeKey: report.game_mode_key,
    batteryState: report.battery_state,
  };
}

const labels = readdirSync(folder)
  .map((name) => /^bench-(.+)\.json$/.exec(name)?.[1])
  .filter(Boolean)
  .sort();
console.log(
  "| Run | Game Mode key | fps | 1% low fps | interval p95 ms | frame work ms | CPU % (app) | CPU % (Instruments) | memory max MB | CPU impact | GPU impact | display impact | system %/h | battery | heat max | charging s |",
);
console.log("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
for (const label of labels) {
  const app = reportSummary(JSON.parse(readFileSync(join(folder, `bench-${label}.json`), "utf8")));
  const trace = join(folder, `${label}.trace`);
  const tools = existsSync(trace) ? traceSummary(trace) : null;
  const battery = app.battery.map((level) => (level >= 0 ? `${Math.round(level * 100)}%` : "?"));
  console.log(
    [
      label, app.gameModeKey, round(app.fps), round(app.low1), round(app.p95, 2),
      round(app.work, 2), round(app.cpu), tools ? round(tools.cpuPercent) : "-",
      round(app.memory), tools ? round(tools.cpuImpact, 2) : "-",
      tools ? round(tools.gpuImpact, 2) : "-", tools ? round(tools.displayImpact, 2) : "-",
      tools ? round(tools.systemPercentPerHour, 2) : "-", battery.join(" → "), app.thermal,
      tools ? round(tools.chargingSeconds) : "-",
    ].join(" | ").replace(/^/, "| ").replace(/$/, " |"),
  );
}
