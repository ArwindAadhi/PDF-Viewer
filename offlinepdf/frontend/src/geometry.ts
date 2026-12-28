import type { Geom, PageView, Rect, View } from "./types";

export const PT = 96 / 72; // CSS pixels per point at 100 %
export const GAP = 14;
export const PAD = 20;
export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 16;
/** Chromium cannot lay out elements much taller than this. */
const MAX_HEIGHT = 30_000_000;

export interface Slot { index: number; x: number; w: number; h: number; y: number }
export interface Row { top: number; height: number; width: number; slots: Slot[] }
export interface Layout { rows: Row[]; height: number; width: number; scale: number; rowOf: number[] }

export function rowsOf(count: number, spread: boolean, cover: boolean): number[][] {
  const out: number[][] = [];
  for (let i = 0; i < count; ) {
    const n = spread && !(cover && i === 0) ? 2 : 1;
    out.push(Array.from({ length: Math.min(n, count - i) }, (_, k) => i + k));
    i += n;
  }
  return out;
}

const median = (v: number[]) => [...v].sort((a, b) => a - b)[Math.floor(v.length / 2)] ?? 1;

export function layout(pages: PageView[], v: View, vw: number, vh: number): Layout {
  const groups = rowsOf(pages.length, v.spread, v.cover);
  const widths = groups.map((g) => g.reduce((s, i) => s + pages[i].w, 0));
  const heights = groups.map((g) => Math.max(...g.map((i) => pages[i].h)));
  const rowOf: number[] = [];
  groups.forEach((g, r) => g.forEach((i) => (rowOf[i] = r)));
  let scale = v.zoom * PT;
  if (v.fit !== "none") {
    // One odd page must not shrink the whole document, so continuous view fits the usual page.
    const cur = rowOf[Math.min(v.page, pages.length - 1)] ?? 0;
    const w = v.continuous ? median(widths) : widths[cur];
    const h = v.continuous ? median(heights) : heights[cur];
    scale = Math.max(40, vw - PAD * 2) / w;
    if (v.fit === "page") scale = Math.min(scale, Math.max(40, vh - PAD * 2) / h);
  }
  const total = heights.reduce((a, b) => a + b, 0);
  scale = Math.min(Math.max(scale, MIN_ZOOM * PT), MAX_ZOOM * PT, MAX_HEIGHT / total);
  const width = Math.max(vw, Math.floor(Math.max(...widths) * scale + PAD * 2));
  let top = PAD;
  const rows = groups.map((g, r) => {
    const rw = widths[r] * scale, rh = heights[r] * scale;
    let x = (width - rw) / 2;
    const slots = g.map((i) => {
      const w = pages[i].w * scale, h = pages[i].h * scale;
      const s = { index: i, x, w, h, y: (rh - h) / 2 };
      x += w;
      return s;
    });
    const row = { top, height: rh, width: rw, slots };
    top += rh + GAP;
    return row;
  });
  return { rows, height: top - GAP + PAD, width, scale, rowOf };
}

/** Index of the row at a vertical position (binary search). */
export function rowAt(l: Layout, y: number): number {
  let a = 0, b = l.rows.length - 1;
  while (a < b) {
    const m = (a + b + 1) >> 1;
    if (l.rows[m].top <= y) a = m; else b = m - 1;
  }
  return a;
}

/** User space to view space (points, origin top-left, y down). */
export function toView(g: Geom, x: number, y: number): [number, number] {
  const [l, b, r, t] = g.bbox;
  switch (g.rot & 3) {
    case 1: return [y - b, x - l];
    case 2: return [r - x, y - b];
    case 3: return [t - y, r - x];
    default: return [x - l, t - y];
  }
}
export function toPage(g: Geom, x: number, y: number): [number, number] {
  const [l, b, r, t] = g.bbox;
  switch (g.rot & 3) {
    case 1: return [y + l, x + b];
    case 2: return [r - x, y + b];
    case 3: return [r - y, t - x];
    default: return [x + l, t - y];
  }
}
export function rectToView(g: Geom, q: Rect | number[]): { x: number; y: number; w: number; h: number } {
  const [a, b] = toView(g, q[0], q[1]), [c, d] = toView(g, q[2], q[3]);
  return { x: Math.min(a, c), y: Math.min(b, d), w: Math.abs(c - a), h: Math.abs(d - b) };
}
export function rectToPage(g: Geom, x0: number, y0: number, x1: number, y1: number): Rect {
  const [a, b] = toPage(g, x0, y0), [c, d] = toPage(g, x1, y1);
  return [Math.min(a, c), Math.min(b, d), Math.max(a, c), Math.max(b, d)];
}
/** SVG matrix that maps user space to view space. */
export function matrix(g: Geom): string {
  const [e, f] = toView(g, 0, 0), [a, b] = toView(g, 1, 0), [c, d] = toView(g, 0, 1);
  return `matrix(${a - e} ${b - f} ${c - e} ${d - f} ${e} ${f})`;
}

/** Merges character boxes into one area per run of text on a line. */
export function lineRects(boxes: number[], from: number, to: number): Rect[] {
  const out: Rect[] = [];
  for (let i = from; i < to; i++) {
    const b = boxes.slice(i * 4, i * 4 + 4) as Rect;
    if (b.length < 4 || (b[2] - b[0] <= 0 && b[3] - b[1] <= 0)) continue;
    const p = out[out.length - 1];
    const h = b[3] - b[1], w = b[2] - b[0];
    const sameRow = p && Math.min(p[3], b[3]) - Math.max(p[1], b[1]) > 0.5 * Math.min(p[3] - p[1], h) && b[0] - p[2] < 3 * h && p[0] - b[2] < 3 * h;
    const sameCol = p && !sameRow && Math.min(p[2], b[2]) - Math.max(p[0], b[0]) > 0.5 * Math.min(p[2] - p[0], w) && Math.abs(b[1] - p[3]) < w * 0.6 && w > h;
    if (sameRow || sameCol) out[out.length - 1] = [Math.min(p[0], b[0]), Math.min(p[1], b[1]), Math.max(p[2], b[2]), Math.max(p[3], b[3])];
    else out.push([...b]);
  }
  return out;
}

/** Nearest character to a point in user space, or -1. `edge` returns the gap index for selections. */
export function charAt(boxes: number[], x: number, y: number, within = Infinity, edge = false, rot = 0): number {
  let best = -1, dist = Infinity;
  for (let i = 0; i * 4 < boxes.length; i++) {
    const l = boxes[i * 4], b = boxes[i * 4 + 1], r = boxes[i * 4 + 2], t = boxes[i * 4 + 3];
    if (r <= l && t <= b) continue;
    const dx = Math.max(l - x, 0, x - r), dy = Math.max(b - y, 0, y - t);
    // Along the reading direction distance counts less, so the end of a line is easy to reach.
    const d = rot % 2 ? dx * 4 + dy : dx + dy * 4;
    if (d < dist) { dist = d; best = i; }
  }
  if (best < 0 || dist > within) return -1;
  if (edge && x > (boxes[best * 4] + boxes[best * 4 + 2]) / 2) return best + 1;
  return best;
}
