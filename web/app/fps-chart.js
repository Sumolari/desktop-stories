// With ?debug: a live chart of the frame rate of the last seconds in the debug panel. The
// gray line is the rate of each display frame (1000 / its interval). The blue line is the
// mean rate of the window, the orange line the 1% low: the rate of the frame interval that
// only 1% of the frames go over (the 99th percentile). The page records one number in each
// frame and draws the chart only 4 times in each second, so the chart costs almost nothing.

const WINDOW_MS = 5000;
const REDRAW_MS = 250;
const CAPACITY = 2048;
const TOP_FPS = 130;
const GUIDES = [30, 60, 120];
const COLORS = { frames: "#8a8a8a", mean: "#338ced", low: "#e76624", text: "#ffffff", guide: "#ffffff33" };

/** The chart in `canvas`: call `frame(time, interval)` in each display frame. */
export function createFpsChart(canvas) {
  const times = new Float64Array(CAPACITY);
  const intervals = new Float32Array(CAPACITY);
  let head = 0;
  let count = 0;
  let drawn = 0;
  const context = canvas.getContext("2d");
  const width = canvas.clientWidth || 260;
  const height = canvas.clientHeight || 90;
  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.round(width * dpr);
  canvas.height = Math.round(height * dpr);

  /** The frames of the window, oldest first: [time, interval] pairs. */
  function windowFrames(now) {
    const out = [];
    for (let i = 0; i < count; i += 1) {
      const at = (head - count + i + CAPACITY) % CAPACITY;
      if (now - times[at] <= WINDOW_MS) out.push([times[at], intervals[at]]);
    }
    return out;
  }

  function draw(now) {
    const frames = windowFrames(now);
    if (frames.length < 2) return;
    const sum = frames.reduce((total, [, ms]) => total + ms, 0);
    const mean = (frames.length * 1000) / sum;
    const sorted = frames.map(([, ms]) => ms).sort((a, b) => a - b);
    const low = 1000 / sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * 0.99))];
    const legend = 14;
    const plot = height - legend;
    const y = (fps) => legend + plot - (Math.min(fps, TOP_FPS) / TOP_FPS) * plot;
    const x = (time) => ((time - (now - WINDOW_MS)) / WINDOW_MS) * (width - 34);

    context.setTransform(dpr, 0, 0, dpr, 0, 0);
    context.clearRect(0, 0, width, height);
    context.font = "10px system-ui";
    context.textBaseline = "middle";
    context.lineWidth = 1;
    context.strokeStyle = COLORS.guide;
    context.fillStyle = "#ffffff99";
    for (const fps of GUIDES) {
      context.beginPath();
      context.moveTo(0, y(fps));
      context.lineTo(width - 34, y(fps));
      context.stroke();
      context.fillText(String(fps), width - 30, y(fps));
    }

    context.strokeStyle = COLORS.frames;
    context.beginPath();
    frames.forEach(([time, ms], i) => {
      const point = [x(time), y(1000 / ms)];
      if (i === 0) context.moveTo(...point);
      else context.lineTo(...point);
    });
    context.stroke();

    context.lineWidth = 2;
    for (const [fps, color] of [[mean, COLORS.mean], [low, COLORS.low]]) {
      context.strokeStyle = color;
      context.beginPath();
      context.moveTo(0, y(fps));
      context.lineTo(width - 34, y(fps));
      context.stroke();
    }

    let left = 0;
    for (const [name, color] of [
      ["frames", COLORS.frames],
      [`mean ${mean.toFixed(1)}`, COLORS.mean],
      [`1% low ${low.toFixed(1)} fps`, COLORS.low],
    ]) {
      context.fillStyle = color;
      context.fillRect(left, legend / 2 - 1, 10, 2);
      context.fillStyle = COLORS.text;
      context.fillText(name, left + 13, legend / 2);
      left += context.measureText(name).width + 22;
    }
  }

  return {
    frame(time, interval) {
      times[head] = time;
      intervals[head] = interval;
      head = (head + 1) % CAPACITY;
      count = Math.min(count + 1, CAPACITY);
      if (time - drawn < REDRAW_MS) return;
      drawn = time;
      draw(time);
    },
  };
}
