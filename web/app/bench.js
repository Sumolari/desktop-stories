// The benchmark of the page (`?bench`, or `?bench=30` for 30 seconds of each seed): the
// scripted player of the native benchmark (`crates/da-ui-rendering/tests/benchmark.rs`)
// plays one minute in each world of the benchmark seeds, with the renderer that the page
// chose. The page measures each display frame: the time between two frames and the work of
// the page. At the end it shows the results and uploads them to `da-web serve`
// (web/metrics/bench-<time>.json). While it runs, it uploads its progress every
// `PROGRESS_MS` (web/metrics/bench-<time>-progress.json): when the browser stops the page
// (a reload in the middle of a run), the last progress tells what the page did before.

/** Frame-interval buckets in ms: up to 120 Hz, 60 Hz, 30 Hz, and slower. */
export const BUCKETS = [9.2, 17.5, 34];

/** The count of each bucket of `BUCKETS` (and one more for the slower frames). */
export function histogram(intervals) {
  const counts = new Array(BUCKETS.length + 1).fill(0);
  for (const ms of intervals) {
    const index = BUCKETS.findIndex((limit) => ms <= limit);
    counts[index < 0 ? BUCKETS.length : index] += 1;
  }
  return counts;
}

/** The text of a histogram: "≤120Hz 50 ≤60Hz 9 ≤30Hz 1 slower 0". */
export function histogramText(counts) {
  const names = ["≤120Hz", "≤60Hz", "≤30Hz", "slower"];
  return counts.map((count, i) => `${names[i]} ${count}`).join(" ");
}

const sorted = (values) => [...values].sort((a, b) => a - b);
const at = (values, part) => values[Math.min(values.length - 1, Math.floor(values.length * part))] ?? 0;
const round = (value) => Math.round(value * 100) / 100;

/** The names of the parts of `WebGame::ui_frame_parts`. */
const PARTS = ["ui", "fog", "upload", "draw", "present"];
/** The time between two progress uploads. */
const PROGRESS_MS = 5000;
/** A frame with more work than this (in ms) is slow: it does not fit in a 120 Hz frame. */
const SLOW_MS = 8.3;

/** The mean of each Rust part of `frames`, by name. */
function meanParts(frames) {
  const out = {};
  PARTS.forEach((name, i) => {
    const sum = frames.reduce((total, frame) => total + (frame.parts[i] ?? 0), 0);
    out[name] = round(sum / Math.max(frames.length, 1));
  });
  return out;
}

/** The summary of the frames of one seed. */
function summary(seed, frames, stats, renderer) {
  const intervals = sorted(frames.map((frame) => frame.interval));
  const works = sorted(frames.map((frame) => frame.work));
  const seconds = intervals.reduce((sum, ms) => sum + ms, 0) / 1000;
  return {
    seed,
    renderer,
    frames: frames.length,
    fps: round(frames.length / Math.max(seconds, 0.001)),
    // The rate of the frame interval that only 1% of the frames go over.
    low1: round(1000 / Math.max(at(intervals, 0.99), 0.001)),
    interval: {
      p50: round(at(intervals, 0.5)),
      p95: round(at(intervals, 0.95)),
      p99: round(at(intervals, 0.99)),
      max: round(at(intervals, 1)),
    },
    work: {
      mean: round(works.reduce((sum, ms) => sum + ms, 0) / Math.max(works.length, 1)),
      p50: round(at(works, 0.5)),
      p95: round(at(works, 0.95)),
      p99: round(at(works, 0.99)),
      max: round(at(works, 1)),
    },
    histogram: histogram(intervals),
    parts: meanParts(frames),
    slow: (() => {
      const slow = frames.filter((frame) => frame.work > SLOW_MS);
      return { frames: slow.length, parts: meanParts(slow) };
    })(),
    worst: [...frames]
      .sort((a, b) => b.work - a.work)
      .slice(0, 5)
      .map((frame) => ({ work: round(frame.work), parts: frame.parts.map(round) })),
    played: JSON.parse(stats || "{}"),
  };
}

/**
 * Makes the benchmark of `game`. `start()` starts the first seed in place of the start of
 * the program; `frame(time, work, parts)` counts each display frame (`parts`: the Rust
 * parts of `WebGame::ui_frame_parts`). `show(text)` shows the
 * results, `renderer()` names the renderer of the page, and `status()` gives what the
 * progress uploads keep (for example the memory size).
 */
export function createBench(game, { seconds, show, renderer, status }) {
  const count = game.constructor.bench_seed_count();
  const session = new Date().toISOString().replace(/[:.]/g, "-");
  const results = [];
  let index = -1;
  let seed = 0;
  let started = 0;
  let last = 0;
  let frames = [];
  let done = false;
  let sent = 0;
  const history = [];

  function upload(name, report) {
    const body = new FormData();
    body.append("file", new Blob([JSON.stringify(report, null, 1)], { type: "application/json" }), name);
    fetch("upload?path=/metrics", { method: "POST", body, redirect: "manual" }).catch(() => {});
  }

  function progress(time) {
    if (time - sent < PROGRESS_MS) return;
    sent = time;
    history.push({ seed_index: index, seconds: round((time - started) / 1000), frames: frames.length, ...status?.() });
    upload(`bench-${session}-progress.json`, {
      session,
      agent: navigator.userAgent,
      viewport: `${innerWidth}x${innerHeight}@${devicePixelRatio}`,
      renderer: renderer(),
      history,
      results,
    });
  }

  function next(time) {
    index += 1;
    if (index >= count) {
      finish();
      return;
    }
    seed = game.bench_start(index);
    started = time;
    last = 0;
    frames = [];
    show(`Benchmark: seed ${index + 1} of ${count} (${seed})…`);
  }

  function finish() {
    done = true;
    game.bench_stop();
    const report = { session, seconds, agent: navigator.userAgent, viewport: `${innerWidth}x${innerHeight}@${devicePixelRatio}`, results };
    const lines = results.map(
      (result) =>
        `seed ${result.seed}: ${result.fps} fps (1% low ${result.low1}), interval p50 ${result.interval.p50} p95 ${result.interval.p95} max ${result.interval.max} ms; ` +
        `work p50 ${result.work.p50} p95 ${result.work.p95} max ${result.work.max} ms; ${histogramText(result.histogram)}; ` +
        `${result.slow.frames} slow frames, their rust ms: ${PARTS.map((name) => `${name} ${result.slow.parts[name]}`).join(" ")}`,
    );
    show(`Benchmark done (${results[0]?.renderer ?? "?"}):\n${lines.join("\n")}`);
    upload(`bench-${session}.json`, report);
  }

  return {
    start() {
      next(performance.now());
    },
    frame(time, work, parts) {
      if (done || index < 0) return;
      if (last > 0) frames.push({ interval: time - last, work, parts: Array.from(parts ?? []) });
      last = time;
      progress(time);
      if (time - started < seconds * 1000) return;
      results.push(summary(seed, frames, game.bench_stats(), renderer()));
      next(time);
    },
  };
}
