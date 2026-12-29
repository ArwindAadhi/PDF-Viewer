import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { charAt, GAP, layout, MAX_ZOOM, MIN_ZOOM, PT, rowAt, toPage, toView, type Layout } from "../geometry";
import { pinch } from "../platform";
import { get, goTo, patchTab, set, setView, tabOf, useStore } from "../store";
import type { Tab } from "../types";
import { metas, texts } from "./cache";
import { Page } from "./Page";

interface Anchor { page: number; fx: number; fy: number; ax: number; ay: number }

/** Views register here so toolbar zoom can keep the middle of the page in place. */
export const viewports = new Map<number, { zoomBy: (f: number, at?: [number, number]) => void; zoomTo: (z: number) => void; scale: () => number; step: (dir: 1 | -1) => void; el: HTMLDivElement }>();

export function Viewport({ tab, active, onFocus }: { tab: Tab; active: boolean; onFocus?: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<[number, number]>([0, 0]);
  const [scroll, setScroll] = useState<[number, number]>([0, 0]);
  const tool = useStore((s) => s.tool);
  const { view, state } = tab;
  const id = tab.id;
  const l = useMemo(() => (size[0] ? layout(state.pages, view, size[0], size[1]) : null), [state.pages, view.zoom, view.fit, view.spread, view.cover, view.continuous, size, view.continuous ? 0 : view.page]);
  const cur = useRef<Layout | null>(null);
  const anchor = useRef<Anchor | null>(null);
  const pinned = useRef(false);
  const lastJump = useRef(0);
  /** After a jump or zoom the current page stays current until the reader scrolls, even if it is too short to fill the view. */
  const held = useRef<number | null>(null);

  useLayoutEffect(() => {
    const el = box.current!;
    const read = () => setSize((s) => (s[0] === el.clientWidth && s[1] === el.clientHeight ? s : [el.clientWidth, el.clientHeight]));
    read();
    const o = new ResizeObserver(read);
    o.observe(el);
    return () => o.disconnect();
  }, []);

  const single = !view.continuous;
  const rowIndex = l ? l.rowOf[view.page] ?? 0 : 0;
  const offset = l && single ? l.rows[rowIndex].top - PADTOP(l, rowIndex, size[1]) : 0;

  /** Remembers which spot of which page sits at (ax, ay) in the viewport. */
  const capture = useCallback((ax: number, ay: number, exact = false) => {
    const el = box.current, m = cur.current;
    if (!el || !m) return;
    const off = single ? m.rows[m.rowOf[tabOf(id)?.view.page ?? 0] ?? 0].top - PADTOP(m, m.rowOf[tabOf(id)?.view.page ?? 0] ?? 0, el.clientHeight) : 0;
    const y = el.scrollTop + ay + off, x = el.scrollLeft + ax;
    const row = m.rows[single ? m.rowOf[tabOf(id)?.view.page ?? 0] ?? 0 : rowAt(m, y)];
    // Between two facing pages the current page wins, so leaving two-page view does not turn the page.
    const slot = (exact ? undefined : row.slots.find((s) => s.index === tabOf(id)?.view.page)) ?? row.slots.find((s) => x < s.x + s.w) ?? row.slots[row.slots.length - 1];
    anchor.current = { page: slot.index, fx: (x - slot.x) / slot.w, fy: (y - row.top - slot.y) / slot.h, ax, ay };
  }, [id, single]);

  // After any layout change (zoom, panel, window size, page sizes) put the remembered spot back.
  useLayoutEffect(() => {
    const el = box.current;
    if (!l || !el) return;
    const first = cur.current === null;
    cur.current = l;
    const uidPage = view.page;
    if (first) {
      const row = l.rows[l.rowOf[uidPage] ?? 0];
      if (!single) el.scrollTop = row.top + view.fy * row.height - (view.fy ? 0 : GAP / 2);
      el.scrollLeft = (l.width - size[0]) / 2;
    } else if (anchor.current) {
      const a = anchor.current;
      const row = l.rows[l.rowOf[Math.min(a.page, l.rowOf.length - 1)]];
      const slot = row.slots.find((s) => s.index === a.page) ?? row.slots[0];
      const off = single ? row.top - PADTOP(l, l.rowOf[a.page] ?? 0, size[1]) : 0;
      el.scrollTop = row.top - off + slot.y + a.fy * slot.h - a.ay;
      el.scrollLeft = slot.x + a.fx * slot.w - a.ax;
    }
    pinned.current = false;
    held.current = el.scrollTop;
    setScroll([el.scrollLeft, el.scrollTop]);
    capture(size[0] / 2, Math.min(80, size[1] / 4));
  }, [l]);

  // Page order changes (edits) keep the page the reader was on.
  const order = useRef(state.pages);
  useLayoutEffect(() => {
    if (order.current !== state.pages) {
      order.current = state.pages;
      if (anchor.current && l) {
        const el = box.current!;
        const row = l.rows[l.rowOf[view.page] ?? 0];
        const want = row.top - GAP / 2;
        if (!single && (el.scrollTop < want - row.height || el.scrollTop > want + row.height)) el.scrollTop = want;
      }
    }
  }, [state.pages]);

  const onScroll = () => {
    const el = box.current!, m = cur.current;
    if (!m) return;
    setScroll([el.scrollLeft, el.scrollTop]);
    if (pinned.current) return;
    capture(size[0] / 2, Math.min(80, size[1] / 4));
    if (held.current !== null && Math.abs(held.current - el.scrollTop) < 2) return;
    held.current = null;
    if (!single) {
      const r = rowAt(m, el.scrollTop + el.clientHeight * 0.4);
      const page = m.rows[r].slots[0].index;
      const t = tabOf(id);
      const spread = m.rows[r].slots.some((s) => s.index === t?.view.page);
      const top = rowAt(m, el.scrollTop + 1);
      setView(id, { page: spread ? t!.view.page : page, fy: top === r ? Math.max(0, (el.scrollTop - m.rows[r].top) / m.rows[r].height) : 0 });
    }
  };

  useEffect(() => {
    const j = tab.jump;
    if (!j || !l || j.n === lastJump.current) return;
    lastJump.current = j.n;
    const el = box.current!;
    const row = l.rows[l.rowOf[j.page] ?? 0];
    const slot = row.slots.find((s) => s.index === j.page) ?? row.slots[0];
    const base = single ? row.top - PADTOP(l, l.rowOf[j.page] ?? 0, size[1]) : 0;
    if (j.y === undefined) {
      el.scrollTop = single ? 0 : row.top - GAP / 2;
      held.current = el.scrollTop;
    } else {
      // Bring one character into view without moving if it is already comfortable.
      const p = state.pages[j.page];
      setView(id, { page: j.page });
      void Promise.all([metas.get(id, p.uid, p.key), texts.get(id, p.uid, p.key)]).then(([m, t]) => {
        const c = (-j.y! - 1) * 4;
        if (!(c + 3 < t.boxes.length)) return;
        const [vx, vy] = toView(m.geom, t.boxes[c], t.boxes[c + 3]);
        const k = slot.w / p.w;
        const y = row.top - base + slot.y + vy * k, x = slot.x + vx * k;
        if (y < el.scrollTop + 60 || y > el.scrollTop + el.clientHeight - 80) el.scrollTop = y - el.clientHeight * 0.35;
        held.current = el.scrollTop;
        if (x < el.scrollLeft + 20 || x > el.scrollLeft + el.clientWidth - 80) el.scrollLeft = x - el.clientWidth * 0.3;
      });
    }
  }, [tab.jump, l]);

  const zoomBy = useCallback((f: number, at?: [number, number]) => {
    const m = cur.current, el = box.current;
    if (!m || !el) return;
    capture(at?.[0] ?? el.clientWidth / 2, at?.[1] ?? el.clientHeight / 2, at !== undefined);
    pinned.current = true;
    const zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, (m.scale / PT) * f));
    setView(id, { zoom, fit: "none" });
  }, [capture, id]);

  const step = useCallback((dir: 1 | -1) => {
    const t = tabOf(id), m = cur.current;
    if (!t || !m) return;
    const r = (m.rowOf[t.view.page] ?? 0) + dir;
    if (r >= 0 && r < m.rows.length) goTo(id, m.rows[r].slots[0].index);
  }, [id]);

  useEffect(() => {
    const el = box.current!;
    viewports.set(id, { zoomBy, zoomTo: (z) => zoomBy((z * PT) / (cur.current?.scale ?? PT)), scale: () => (cur.current?.scale ?? PT) / PT, step, el });
    // React's wheel listener is passive, and Ctrl+wheel must be stopped from zooming the interface.
    let flip = 0;
    const wheel = (e: WheelEvent) => {
      if (e.ctrlKey) {
        e.preventDefault();
        const b = el.getBoundingClientRect();
        zoomBy(Math.exp(-Math.max(-120, Math.min(120, e.deltaY)) * 0.0018), [e.clientX - b.left, e.clientY - b.top]);
      } else if (!tabOf(id)?.view.continuous) {
        const end = e.deltaY > 0 ? el.scrollTop + el.clientHeight >= el.scrollHeight - 1 : el.scrollTop <= 0;
        if (end && e.timeStamp - flip > 220) {
          flip = e.timeStamp;
          step(e.deltaY > 0 ? 1 : -1);
        }
      }
    };
    el.addEventListener("wheel", wheel, { passive: false });
    return () => {
      el.removeEventListener("wheel", wheel);
      if (viewports.get(id)?.el === el) viewports.delete(id);
    };
  }, [id, zoomBy, step]);

  // Optional linked scrolling between the two halves of split view.
  const sync = useStore((s) => s.syncScroll && s.split !== null);
  useEffect(() => {
    if (!sync || !active) return;
    const other = get().split === id ? get().active : get().split;
    if (other !== null && tabOf(other)) goTo(other, view.page);
  }, [sync, active, view.page]);

  // ---- text selection and hand tool ----------------------------------------------------------------------
  const drag = useRef<{ mode: "hand"; x: number; y: number; sl: number; st: number } | { mode: "sel"; a: [number, number] } | null>(null);
  const spot = async (e: { clientX: number; clientY: number }, within: number): Promise<[number, number] | null> => {
    const m = cur.current, el = box.current;
    if (!m || !el) return null;
    const b = el.getBoundingClientRect();
    const y = e.clientY - b.top + el.scrollTop + (single ? m.rows[m.rowOf[tabOf(id)!.view.page]].top - PADTOP(m, m.rowOf[tabOf(id)!.view.page], el.clientHeight) : 0);
    const x = e.clientX - b.left + el.scrollLeft;
    const row = m.rows[single ? m.rowOf[tabOf(id)!.view.page] : rowAt(m, y)];
    const slot = row.slots.find((s) => x < s.x + s.w) ?? row.slots[row.slots.length - 1];
    const p = tabOf(id)!.state.pages[slot.index];
    if (!p || p.blank) return null;
    const [meta, text] = await Promise.all([metas.get(id, p.uid, p.key), texts.get(id, p.uid, p.key)]);
    const k = slot.w / p.w;
    const [ux, uy] = toPage(meta.geom, (x - slot.x) / k, (y - row.top - slot.y) / k);
    const c = charAt(text.boxes, ux, uy, within / k, true, meta.geom.rot);
    return c < 0 ? null : [slot.index, c];
  };
  /** A finger scrolls. Held still on a word it selects it, and moving on from there selects more. */
  const press = useRef<{ t: number; x: number; y: number } | null>(null);
  const release = () => (press.current && clearTimeout(press.current.t), (press.current = null));
  const down = async (e: React.PointerEvent) => {
    onFocus?.();
    if (e.pointerType === "touch" && tool === "select") {
      release();
      if (!e.isPrimary || (e.target as Element).closest("button, input, textarea, select, .annot")) return;
      if (get().selected) set({ selected: null });
      const ev = { clientX: e.clientX, clientY: e.clientY };
      press.current = { x: e.clientX, y: e.clientY, t: window.setTimeout(async () => {
        press.current = null;
        const at = await spot(ev, 24);
        if (!at) return patchTab(id, { sel: null });
        const word = await expand(id, at, 2);
        patchTab(id, { sel: word });
        drag.current = { mode: "sel", a: word.a };
        navigator.vibrate?.(10);
      }, 420) };
      return;
    }
    if (e.button === 1 || (tool === "hand" && e.button === 0)) {
      const el = box.current!;
      drag.current = { mode: "hand", x: e.clientX, y: e.clientY, sl: el.scrollLeft, st: el.scrollTop };
      el.setPointerCapture(e.pointerId);
      e.preventDefault();
      return;
    }
    if ((tool !== "select" && !["highlight", "underline", "strikeout"].includes(tool)) || e.button !== 0 || (e.target as Element).closest("button, input, textarea, select, .annot")) return;
    if (get().selected) set({ selected: null });
    box.current!.setPointerCapture(e.pointerId);
    const ev = { clientX: e.clientX, clientY: e.clientY };
    const prev = tabOf(id)?.sel;
    if (!e.shiftKey) patchTab(id, { sel: null });
    if (e.detail >= 2) {
      const at = await spot(ev, 24);
      if (at) patchTab(id, { sel: await expand(id, at, e.detail) });
      return;
    }
    const start: { mode: "sel"; a: [number, number] } = { mode: "sel", a: [-1, 0] };
    drag.current = start;
    const at = await spot(ev, Infinity);
    if (!at) return;
    if (e.shiftKey && prev) {
      start.a = prev.a;
      patchTab(id, { sel: { a: prev.a, b: at } });
    } else start.a = at;
  };
  const busy = useRef(false);
  const move = async (e: React.PointerEvent) => {
    const d = drag.current, p = press.current;
    if (p && Math.hypot(e.clientX - p.x, e.clientY - p.y) > 10) release();
    if (!d || pinch.on) return;
    if (d.mode === "hand") {
      box.current!.scrollLeft = d.sl - (e.clientX - d.x);
      box.current!.scrollTop = d.st - (e.clientY - d.y);
      return;
    }
    if (busy.current || d.a[0] < 0) return;
    busy.current = true;
    const el = box.current!, b = el.getBoundingClientRect();
    if (e.clientY > b.bottom - 24) el.scrollTop += 24;
    if (e.clientY < b.top + 24) el.scrollTop -= 24;
    const at = await spot({ clientX: e.clientX, clientY: e.clientY }, Infinity).catch(() => null);
    busy.current = false;
    if (at && drag.current === d) patchTab(id, { sel: { a: d.a, b: at } });
  };
  const up = (e: React.PointerEvent) => {
    // A tap on the page puts an old selection away.
    if (press.current && e.type === "pointerup" && tabOf(id)?.sel) patchTab(id, { sel: null });
    release();
    drag.current = null;
  };
  // Two fingers zoom and move. The listener must be able to stop the browser from scrolling, so React's cannot be used.
  useEffect(() => {
    const el = box.current!;
    type Two = { d: number; x: number; y: number };
    let last = null as Two | null, next = null as Two | null, frame = 0;
    const at = (e: TouchEvent) => {
      const [a, b] = [e.touches[0], e.touches[1]], r = el.getBoundingClientRect();
      return { d: Math.max(20, Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY)), x: (a.clientX + b.clientX) / 2 - r.left, y: (a.clientY + b.clientY) / 2 - r.top };
    };
    const start = (e: TouchEvent) => {
      if (e.touches.length !== 2) return;
      if (e.cancelable) e.preventDefault();
      release();
      pinch.on = true;
      drag.current = null;
      last = at(e);
    };
    const go = (e: TouchEvent) => {
      if (drag.current?.mode === "sel" && e.cancelable) e.preventDefault();
      if (!last || e.touches.length !== 2) return;
      if (e.cancelable) e.preventDefault();
      next = at(e);
      frame ||= requestAnimationFrame(() => {
        frame = 0;
        if (!last || !next) return;
        el.scrollLeft -= next.x - last.x;
        el.scrollTop -= next.y - last.y;
        if (Math.abs(next.d / last.d - 1) > 0.004) zoomBy(next.d / last.d, [next.x, next.y]);
        else next.d = last.d;
        last = next;
      });
    };
    const end = (e: TouchEvent) => {
      if (e.touches.length < 2) last = next = null;
      // Fingers rarely leave at the same moment, and the last one must not draw or select.
      if (!e.touches.length) setTimeout(() => (pinch.on = false));
    };
    el.addEventListener("touchstart", start, { passive: false });
    el.addEventListener("touchmove", go, { passive: false });
    el.addEventListener("touchend", end);
    el.addEventListener("touchcancel", end);
    return () => {
      cancelAnimationFrame(frame);
      el.removeEventListener("touchstart", start);
      el.removeEventListener("touchmove", go);
      el.removeEventListener("touchend", end);
      el.removeEventListener("touchcancel", end);
    };
  }, [zoomBy]);

  const slots = [];
  if (l) {
    const y0 = scroll[1] + offset, y1 = y0 + size[1];
    const from = single ? rowIndex : Math.max(0, rowAt(l, y0 - size[1] * 0.75));
    for (let r = from; r < l.rows.length && (single ? r === rowIndex : l.rows[r].top < y1 + size[1]); r++) {
      const row = l.rows[r];
      for (const s of row.slots) {
        const top = row.top + s.y;
        const visible = top < y1 && top + s.h > y0;
        const clip = visible ? ([Math.max(0, scroll[0] - s.x), Math.max(0, y0 - top), Math.min(s.w, scroll[0] + size[0] - s.x), Math.min(s.h, y1 - top)] as [number, number, number, number]) : null;
        slots.push(<Page key={state.pages[s.index].uid} tab={tab} page={state.pages[s.index]} index={s.index} x={s.x} y={top - offset} w={s.w} h={s.h} visible={visible} clip={clip && clip[2] > clip[0] && clip[3] > clip[1] ? clip : null} active={active && s.index === view.page} />);
      }
    }
  }
  const bg = useStore((s) => s.ui.background);
  const h = l ? (single ? Math.max(size[1], l.rows[rowIndex].height + 2 * 20) : l.height) : 0;
  return (
    <div ref={box} className={`viewport tool-${tool}`} style={bg ? { background: bg } : undefined} tabIndex={0} role="document" aria-label={tab.name} data-doc={id}
      onScroll={onScroll} onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up} onFocus={onFocus}>
      <div className="sheet" style={{ width: l?.width, height: h }}>{slots}</div>
    </div>
  );
}

const PADTOP = (l: Layout, r: number, vh: number) => Math.max(20, (vh - l.rows[r].height) / 2);

async function expand(doc: number, at: [number, number], clicks: number) {
  const p = tabOf(doc)!.state.pages[at[0]];
  const c = [...(await texts.get(doc, p.uid, p.key)).text];
  const stop = clicks === 2 ? (x: string) => !/[\p{L}\p{N}\p{M}_'’-]/u.test(x) : (x: string) => x === "\n";
  let i = Math.min(at[1], c.length - 1), a = i;
  if (stop(c[i]) && i > 0) a = --i;
  while (a > 0 && !stop(c[a - 1])) a--;
  let b = i;
  while (b < c.length && !stop(c[b])) b++;
  return { a: [at[0], a] as [number, number], b: [at[0], b] as [number, number] };
}
