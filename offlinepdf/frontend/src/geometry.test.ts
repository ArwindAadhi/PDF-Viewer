import { describe, expect, it } from "vitest";
import { charAt, layout, lineRects, rectToPage, rowAt, rowsOf, toPage, toView } from "./geometry";
import type { Geom, PageView, View } from "./types";

const page = (uid: number, w = 600, h = 800): PageView => ({ uid, w, h, key: "", blank: false });
const view: View = { page: 0, fy: 0, zoom: 1, fit: "none", spread: false, cover: false, continuous: true };

describe("page coordinates", () => {
  it("round-trips in every rotation and keeps the corner convention", () => {
    for (const rot of [0, 1, 2, 3]) {
      const g: Geom = { bbox: [10, 20, 610, 820], rot };
      const [x, y] = toView(g, 100, 200);
      const back = toPage(g, x, y);
      expect(back[0]).toBeCloseTo(100);
      expect(back[1]).toBeCloseTo(200);
    }
    // Turned clockwise, the page's top-left corner is shown top-right.
    expect(toView({ bbox: [0, 0, 600, 800], rot: 1 }, 0, 800)).toEqual([800, 0]);
    expect(toView({ bbox: [0, 0, 600, 800], rot: 0 }, 0, 800)).toEqual([0, 0]);
    expect(rectToPage({ bbox: [0, 0, 600, 800], rot: 0 }, 50, 60, 10, 20)).toEqual([10, 740, 50, 780]);
  });
});

describe("layout", () => {
  it("groups spreads with and without a cover", () => {
    expect(rowsOf(5, true, true)).toEqual([[0], [1, 2], [3, 4]]);
    expect(rowsOf(5, true, false)).toEqual([[0, 1], [2, 3], [4]]);
    expect(rowsOf(2, false, true)).toEqual([[0], [1]]);
  });
  it("is not shrunk by one oversized page and finds rows", () => {
    const l = layout([page(1), page(2), page(3, 6000, 8000), page(4)], { ...view, fit: "width" }, 1240, 900);
    expect(l.scale).toBeCloseTo(2);
    expect(rowAt(l, 0)).toBe(0);
    expect(rowAt(l, l.rows[2].top + 5)).toBe(2);
    expect(rowAt(l, 1e9)).toBe(3);
  });
  it("stays inside the browser's height limit", () => {
    const l = layout(Array.from({ length: 10000 }, (_, i) => page(i)), { ...view, zoom: 16 }, 1000, 800);
    expect(l.height).toBeLessThan(33_000_000);
  });
});

describe("text geometry", () => {
  const boxes = [0, 0, 10, 10, 10, 0, 20, 10, 0, -20, 10, -10];
  it("merges characters per line", () => {
    expect(lineRects(boxes, 0, 3)).toEqual([[0, 0, 20, 10], [0, -20, 10, -10]]);
  });
  it("finds the nearest character and the gap", () => {
    expect(charAt(boxes, 11, 5)).toBe(1);
    expect(charAt(boxes, 19, 5, Infinity, true)).toBe(2);
    expect(charAt(boxes, 500, 5, 20)).toBe(-1);
  });
});
