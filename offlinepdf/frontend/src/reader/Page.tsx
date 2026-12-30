import { memo, useEffect, useMemo, useRef, useState } from "react";
import { fetchPage, type Picture } from "../api";
import { lineRects, matrix, rectToPage, rectToView } from "../geometry";
import { goTo, timingFor, useStore, tabOf } from "../store";
import type { Geom, PageMeta, PageText, PageView, Rect, Tab } from "../types";
import { followLink } from "./actions";
import { AnnotLayer, DecorLayer, FormLayer } from "./AnnotLayer";
import { metas, texts } from "./cache";
import { TextLayer } from "./TextLayer";

/** Above this size a page is drawn at lower resolution with a sharp tile over the visible part. */
const MAX_AREA = 9_000_000;
const PREVIEW_MS = 70;

export function free(c: HTMLCanvasElement | null) {
  if (c) c.width = c.height = 0;
}
function put(c: HTMLCanvasElement | null, p: Picture) {
  if (!c) return p.bitmap.close();
  c.width = p.bitmap.width;
  c.height = p.bitmap.height;
  c.getContext("bitmaprenderer")!.transferFromImageBitmap(p.bitmap);
}

interface Props { tab: Tab; page: PageView; index: number; x: number; y: number; w: number; h: number; visible: boolean; clip: Rect | null; active: boolean }

export const Page = memo(function Page({ tab, page, index, x, y, w, h, visible, clip, active }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null), tile = useRef<HTMLCanvasElement>(null);
  const shown = useRef<{ key: string; w: number } | null>(null);
  const [tileBox, setTileBox] = useState<{ x: number; y: number; w: number; h: number; at: string } | null>(null);
  const [error, setError] = useState("");
  const [meta, setMeta] = useState<PageMeta | null>(null);
  const [text, setText] = useState<PageText | null>(null);
  const dpr = window.devicePixelRatio || 1;
  const k = Math.min(1, Math.sqrt(MAX_AREA / (w * h * dpr * dpr)));
  const pw = Math.max(1, Math.round(w * dpr * k)), ph = Math.max(1, Math.round(h * dpr * k));
  const doc = tab.id;
  // Edited annotations are drawn by the interface, so the picture must be made again without the stored ones.
  const hidden = useMemo(() => tab.state.annots.filter((a) => a.page === page.uid).map((a) => a.id).sort().join("|"), [tab.state.annots, page.uid]);
  const want = `${page.key}/${page.uid}/${hidden}`;

  useEffect(() => {
    if (page.blank) return;
    const stop = new AbortController();
    const have = shown.current;
    const fresh = !have || have.key !== want;
    const prio = visible ? 1 : 3;
    const run = async () => {
      const base = { doc, uid: page.uid, w: pw, h: ph, signal: stop.signal };
      try {
        if (!have && visible) {
          const p = await fetchPage({ ...base, prio: 0, budget: PREVIEW_MS });
          put(canvas.current, p);
          mark(doc, p);
          shown.current = { key: want, w: p.complete ? pw : 0 };
          if (p.complete) return setError("");
        }
        const p = await fetchPage({ ...base, prio });
        put(canvas.current, p);
        mark(doc, p);
        shown.current = { key: want, w: pw };
        setError("");
      } catch (e) {
        if (!stop.signal.aborted && (e as { code?: string }).code !== "cancelled") setError(String((e as Error).message ?? e));
      }
    };
    if (!fresh && have.w === pw) return;
    // While zooming, the old picture is stretched until the size settles.
    const t = setTimeout(run, have && !fresh ? 110 : 0);
    return () => {
      clearTimeout(t);
      stop.abort();
    };
  }, [doc, page.uid, want, pw, ph, visible, page.blank]);

  // Sharp tile for the part on screen when the whole page would be too large.
  const need = k < 1 && visible && clip && !page.blank;
  const tileKey = need ? `${want}/${w.toFixed(1)}/${clip.map((v) => Math.round(v)).join()}` : "";
  useEffect(() => {
    if (!need || !meta) return setTileBox(null);
    const stop = new AbortController();
    const t = setTimeout(async () => {
      const s = w / page.w;
      const box = { x: clip[0], y: clip[1], w: clip[2] - clip[0], h: clip[3] - clip[1] };
      const crop = rectToPage(meta.geom, box.x / s, box.y / s, (box.x + box.w) / s, (box.y + box.h) / s);
      try {
        const p = await fetchPage({ doc, uid: page.uid, w: Math.round(box.w * dpr), h: Math.round(box.h * dpr), prio: 1, crop, signal: stop.signal });
        put(tile.current, p);
        setTileBox({ ...box, at: want + w.toFixed(1) });
      } catch { /* the page picture below stays visible */ }
    }, 140);
    return () => {
      clearTimeout(t);
      stop.abort();
    };
  }, [tileKey, meta]);

  useEffect(() => {
    let on = true;
    // Pages that only fly past while scrolling need no links and fields.
    const t = setTimeout(() => metas.get(doc, page.uid, page.key).then((m) => on && setMeta(m)).catch(() => undefined), visible ? 40 : 250);
    return () => (clearTimeout(t), void (on = false));
  }, [doc, page.uid, page.key, visible]);
  // Graphics memory is given back at once, not when the browser next tidies up.
  useEffect(() => {
    const all = [canvas.current, tile.current];
    return () => all.forEach(free);
  }, []);
  const hits = useMemo(() => tab.search?.hits.map((x, i) => ({ ...x, i })).filter((x) => x.uid === page.uid) ?? [], [tab.search?.hits, page.uid]);
  const sel = selRange(tab, index);
  const wantText = hits.length > 0 || sel !== null || (visible && active);
  useEffect(() => {
    if (!wantText || page.blank) return;
    let on = true;
    texts.get(doc, page.uid, page.key).then((t) => on && setText(t)).catch(() => undefined);
    return () => void (on = false);
  }, [doc, page.uid, page.key, wantText, page.blank]);

  const editing = useStore((s) => s.tool === "edittext" && s.chrome === "full");
  const scale = w / page.w;
  const geom = meta?.geom;
  return (
    <div className="page" data-index={index} data-uid={page.uid} data-ready={geom && text ? "" : undefined} style={{ left: x, top: y, width: w, height: h }} role="img" aria-label={`Page ${index + 1} of ${tab.state.pages.length}`}>
      <div className="paper">
        {tab.state.decor?.background && <div className="page-bg" style={{ background: tab.state.decor.background }} />}
        <canvas ref={canvas} className={tab.state.decor?.background ? "multiply" : ""} />
        <canvas ref={tile} style={tileBox && tileBox.at === want + w.toFixed(1) ? { left: tileBox.x, top: tileBox.y, width: tileBox.w, height: tileBox.h, right: "auto", bottom: "auto" } : { display: "none" }} />
      </div>
      {geom && text && (hits.length > 0 || sel) && (
        <svg className="marks" viewBox={`0 0 ${page.w} ${page.h}`} aria-hidden>
          <g transform={matrix(geom)}>
            {hits.map((x) => <Rects key={x.i} className={x.i === tab.search!.at ? "hit now" : "hit"} rects={lineRects(text.boxes, x.start, x.end)} />)}
            {sel && <Rects className="sel" rects={lineRects(text.boxes, sel[0], sel[1] === Infinity ? text.boxes.length / 4 : sel[1])} />}
          </g>
        </svg>
      )}
      {geom && <DecorLayer decor={tab.state.decor} page={page} index={index} count={tab.state.pages.length} title={tab.state.meta?.Title || tab.name} />}
      {geom && <Links meta={meta} geom={geom} scale={scale} tab={tab} />}
      {geom && <FormLayer tab={tab} page={page} geom={geom} scale={scale} active={visible} />}
      {geom && <AnnotLayer tab={tab} page={page} geom={geom} scale={scale} meta={meta} text={text} />}
      {geom && visible && editing && !page.blank && <TextLayer tab={tab} page={page} geom={geom} active={active} />}
      {error && <div className="page-error">{error}</div>}
      {visible && active && text && <p className="sr-only">{text.text}</p>}
    </div>
  );
});

function mark(doc: number, p: Picture) {
  const t = timingFor(doc);
  if (!t || t.sharp) return;
  // Two frames later the browser has presented the canvas.
  requestAnimationFrame(() => requestAnimationFrame(() => {
    const now = performance.now();
    if (!t.first) {
      t.first = now;
      t.source = p.source;
    }
    if (p.complete && !t.sharp) t.sharp = now;
  }));
}

function selRange(tab: Tab, i: number): [number, number] | null {
  if (!tab.sel) return null;
  let { a, b } = tab.sel;
  if (b[0] < a[0] || (b[0] === a[0] && b[1] < a[1])) [a, b] = [b, a];
  if (i < a[0] || i > b[0]) return null;
  const r: [number, number] = [i === a[0] ? a[1] : 0, i === b[0] ? b[1] : Infinity];
  return r[1] > r[0] ? r : null;
}

const Rects = ({ rects, className }: { rects: Rect[]; className: string }) => (
  <>{rects.map((r, i) => <rect key={i} className={className} x={r[0]} y={r[1]} width={r[2] - r[0]} height={r[3] - r[1]} />)}</>
);

function Links({ meta, geom, scale, tab }: { meta: PageMeta; geom: Geom; scale: number; tab: Tab }) {
  const tool = useStore((s) => s.tool);
  if (tool !== "select" && tool !== "hand") return null;
  return (
    <>
      {meta.links.map((l, i) => {
        const r = rectToView(geom, l.rect);
        const go = () => (l.page !== null ? tabOf(tab.id) && goTo(tab.id, l.page) : void followLink(l.uri!));
        return <button key={i} className="link" tabIndex={-1} title={l.uri ?? `Go to page ${l.page! + 1}`} aria-label={l.uri ?? `Go to page ${l.page! + 1}`} style={{ left: r.x * scale, top: r.y * scale, width: r.w * scale, height: r.h * scale }} onClick={go} />;
      })}
    </>
  );
}
