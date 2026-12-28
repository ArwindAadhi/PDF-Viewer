import { newId } from "../api";
import { edit, get, set, tabOf, type Tool } from "../store";
import type { Annot, FileAnnot, Rect, Tab } from "../types";
import { lineRects } from "../geometry";
import { metas, texts } from "./cache";

export const annotId = () => newId("ofpdf-");
export const FONT = "Arial, 'Segoe UI', sans-serif";
export const LINE = 1.2;
export const MARKUP: Tool[] = ["highlight", "underline", "strikeout"];

let ctx: CanvasRenderingContext2D | null = null;
export function measure(text: string, size: number): [number, number] {
  ctx ??= document.createElement("canvas").getContext("2d")!;
  ctx.font = `100px ${FONT}`;
  const lines = text.split("\n");
  return [Math.max(...lines.map((l) => ctx!.measureText(l).width / 100), 0.5) * size + 2, lines.length * size * LINE];
}
/** Annotations written by this app carry their own description; ignore it if another program moved them. */
export function editable(f: FileAnnot, page: number): Annot | null {
  if (!f.data || !f.name) return null;
  try {
    const a = JSON.parse(f.data) as Annot;
    const same = a.rect.every((v, i) => Math.abs(v - f.rect[i]) < 1.5 + a.width);
    return same ? { ...a, id: f.name, page } : null;
  } catch {
    return null;
  }
}
export const fileKey = (f: FileAnnot) => f.name || `#${f.index}`;

export function bounds(points: number[][], pad = 0): Rect {
  const xs = points.flatMap((s) => s.filter((_, i) => i % 2 === 0)), ys = points.flatMap((s) => s.filter((_, i) => i % 2 === 1));
  return [Math.min(...xs) - pad, Math.min(...ys) - pad, Math.max(...xs) + pad, Math.max(...ys) + pad];
}
export function shift(a: Annot, dx: number, dy: number): Annot {
  const r = (q: Rect): Rect => [q[0] + dx, q[1] + dy, q[2] + dx, q[3] + dy];
  return { ...a, rect: r(a.rect), quads: a.quads?.map(r), strokes: a.strokes?.map((s) => s.map((v, i) => v + (i % 2 ? dy : dx))) };
}
export function resize(a: Annot, to: Rect): Annot {
  const f = a.rect, kx = (to[2] - to[0]) / (f[2] - f[0] || 1), ky = (to[3] - to[1]) / (f[3] - f[1] || 1);
  return { ...a, rect: to, strokes: a.strokes?.map((s) => s.map((v, i) => (i % 2 ? to[1] + (v - f[1]) * ky : to[0] + (v - f[0]) * kx))) };
}

/** Finds an annotation by id in the edits, or among those stored in the file. */
export async function findAnnot(tab: Tab, id: string): Promise<{ annot: Annot | null; page: number; key: string } | null> {
  const a = tab.state.annots.find((x) => x.id === id);
  if (a) return { annot: a, page: a.page, key: id };
  const [uid, key] = [Number(id.slice(0, id.indexOf(":"))), id.slice(id.indexOf(":") + 1)];
  const p = tab.state.pages.find((x) => x.uid === uid);
  if (!p) return null;
  const f = (await metas.get(tab.id, uid, p.key)).annots.find((x) => fileKey(x) === key);
  return f ? { annot: editable(f, uid), page: uid, key } : null;
}
export const put = (doc: number, annot: Annot) => edit(doc, { op: "putAnnot", annot });
export async function remove(doc: number, id: string) {
  const t = tabOf(doc);
  const f = t && (await findAnnot(t, id));
  if (!t || !f) return;
  if (get().selected === id) set({ selected: null });
  const mine = t.state.annots.some((a) => a.id === id);
  // A changed copy of a stored annotation: hide the stored one as well, or it would come back.
  const p = t.state.pages.find((x) => x.uid === f.page);
  const stored = p && !p.blank && (await metas.get(doc, f.page, p.key)).annots.some((x) => fileKey(x) === f.key);
  if (mine) await edit(doc, { op: "deleteAnnots", ids: [id] });
  if (stored) await edit(doc, { op: "removeExisting", page: f.page, key: f.key });
}

/** Turns the current text selection into highlight, underline or strikeout. */
export async function markSelection(doc: number, kind: "highlight" | "underline" | "strikeout") {
  const t = tabOf(doc);
  if (!t?.sel) return false;
  let { a, b } = t.sel;
  if (b[0] < a[0] || (b[0] === a[0] && b[1] < a[1])) [a, b] = [b, a];
  const st = get().styles[kind], annots: Annot[] = [];
  for (let i = a[0]; i <= b[0]; i++) {
    const p = t.state.pages[i];
    if (!p || p.blank) continue;
    const x = await texts.get(doc, p.uid, p.key);
    const from = i === a[0] ? a[1] : 0, to = i === b[0] ? Math.min(b[1], x.boxes.length / 4) : x.boxes.length / 4;
    const quads = lineRects(x.boxes, from, to);
    if (!quads.length) continue;
    const g = (await metas.get(doc, p.uid, p.key)).geom;
    annots.push({ id: annotId(), page: p.uid, kind, color: st.color, width: st.width, opacity: st.opacity, size: 12, turn: g.rot, quads, rect: bounds(quads), text: [...x.text].slice(from, to).join("").replace(/\s+/g, " ").slice(0, 2000) });
  }
  return annots.length ? edit(doc, { op: "putAnnots", annots }) : false;
}
