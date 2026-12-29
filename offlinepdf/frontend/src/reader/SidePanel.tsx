import { free } from "./Page";
import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronRight, Pencil, Trash2 } from "lucide-react";
import { call, fetchPage } from "../api";
import { ask, edit, fail, goTo, patchTab, setUi, showHit, useStore } from "../store";
import type { Bookmark, OutlineNode, PageView, Tab } from "../types";
import { Btn } from "../ui/bits";
import { followLink } from "./actions";
import { keyName, PHONE } from "../platform";
import { AnnotList } from "./AnnotList";
import { PageTools } from "./PageTools";

export function SidePanel({ tab }: { tab: Tab }) {
  const ui = useStore((s) => s.ui);
  const hasHits = !!tab.search?.query, wide = PHONE ? Math.min(420, Math.round(innerWidth * 0.86)) : ui.panelWidth;
  const tabs = [["pages", "Pages"], ["outline", "Contents"], ["marks", "Bookmarks"], ["annots", "Notes"], ...(hasHits ? [["search", "Results"]] : [])];
  const at = tabs.some((t) => t[0] === ui.panelTab) ? ui.panelTab : "pages";
  const drag = (e: React.PointerEvent) => {
    const x = e.clientX, w = ui.panelWidth;
    const move = (m: PointerEvent) => setUi({ panelWidth: Math.round(Math.max(170, Math.min(520, w + m.clientX - x))) });
    const up = () => (window.removeEventListener("pointermove", move), window.removeEventListener("pointerup", up));
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };
  return (
    <>{PHONE && <div className="shade" onClick={() => setUi({ panel: false })} />}<aside className="panel" style={{ width: wide }} aria-label="Side panel">
      <div className="paneltabs" role="tablist">
        {tabs.map(([k, name]) => <button key={k} role="tab" aria-selected={at === k} className={at === k ? "on" : ""} onClick={() => setUi({ panelTab: k })}>{name}</button>)}
      </div>
      {at === "pages" && <Thumbs tab={tab} width={wide} />}
      {at === "outline" && <Outline tab={tab} />}
      {at === "marks" && <Marks tab={tab} />}
      {at === "annots" && <AnnotList tab={tab} />}
      {at === "search" && <Results tab={tab} />}
      <div className="grip" onPointerDown={drag} role="separator" aria-orientation="vertical" aria-label="Resize panel" />
    </aside></>
  );
}

function Thumb({ doc, page, w, h }: { doc: number; page: PageView; w: number; h: number }) {
  const c = useRef<HTMLCanvasElement>(null);
  const dpr = devicePixelRatio || 1;
  useEffect(() => {
    if (page.blank) return;
    const stop = new AbortController();
    const t = setTimeout(() => fetchPage({ doc, uid: page.uid, w: Math.round(w * dpr), h: Math.round(h * dpr), prio: 4, signal: stop.signal }).then((p) => {
      if (!c.current) return;
      c.current.width = p.bitmap.width;
      c.current.height = p.bitmap.height;
      c.current.getContext("bitmaprenderer")!.transferFromImageBitmap(p.bitmap);
    }).catch(() => undefined), 60);
    return () => (clearTimeout(t), stop.abort());
  }, [doc, page.uid, page.key, w, h, page.blank]);
  useEffect(() => {
    const x = c.current;
    return () => free(x);
  }, []);
  return <canvas ref={c} style={{ width: w, height: h }} />;
}

function Thumbs({ tab, width }: { tab: Tab; width: number }) {
  const box = useRef<HTMLDivElement>(null);
  const [top, setTop] = useState(0), [vh, setVh] = useState(600);
  const [drop, setDrop] = useState<number | null>(null);
  const anchor = useRef(0);
  const { pages } = tab.state;
  const cols = Math.max(1, Math.floor((width - 16) / 150)), cw = Math.floor((width - 24) / cols), tw = cw - 24;
  const maxH = Math.round(tw * 1.42), rh = maxH + 34;
  const rows = Math.ceil(pages.length / cols);
  useEffect(() => {
    const o = new ResizeObserver(() => setVh(box.current!.clientHeight));
    o.observe(box.current!);
    return () => o.disconnect();
  }, []);
  useEffect(() => {
    // Follow the reader, without moving if the thumbnail is already on screen.
    const y = Math.floor(tab.view.page / cols) * rh, el = box.current!;
    if (y < el.scrollTop || y + rh > el.scrollTop + el.clientHeight) el.scrollTop = y - el.clientHeight / 2 + rh / 2;
  }, [tab.view.page, cols, rh]);
  const click = (e: React.MouseEvent, i: number) => {
    const uid = pages[i].uid;
    if (e.shiftKey) {
      const [a, b] = [Math.min(anchor.current, i), Math.max(anchor.current, i)];
      return patchTab(tab.id, { picked: pages.slice(a, b + 1).map((p) => p.uid) });
    }
    anchor.current = i;
    if (e.ctrlKey) return patchTab(tab.id, (t) => ({ picked: t.picked.includes(uid) ? t.picked.filter((x) => x !== uid) : [...t.picked, uid] }));
    // On a phone the first tap goes to the page and a long press starts choosing pages.
    if (PHONE && tab.picked.length) return patchTab(tab.id, (t) => ({ picked: t.picked.includes(uid) ? t.picked.filter((x) => x !== uid) : [...t.picked, uid] }));
    patchTab(tab.id, { picked: [] });
    goTo(tab.id, i);
    if (PHONE) setUi({ panel: false });
  };
  // Pointer-based dragging: native drag events are taken by the window's file drop handler.
  const grab = (e: React.PointerEvent, i: number) => {
    // A finger scrolls the list; pages are moved with "Move pages" there.
    if (e.button !== 0 || e.pointerType === "touch") return;
    const x0 = e.clientX, y0 = e.clientY;
    let to: number | null = null;
    const move = (m: PointerEvent) => {
      if (to === null && Math.hypot(m.clientX - x0, m.clientY - y0) < 8) return;
      const el = box.current!, b = el.getBoundingClientRect();
      if (m.clientY < b.top + 30) el.scrollTop -= 14;
      if (m.clientY > b.bottom - 30) el.scrollTop += 14;
      const r = Math.floor((m.clientY - b.top + el.scrollTop) / rh), c = (m.clientX - b.left - 12) / cw;
      const y = (m.clientY - b.top + el.scrollTop) / rh - r;
      to = Math.max(0, Math.min(pages.length, cols > 1 ? r * cols + Math.max(0, Math.min(cols, Math.round(c))) : r + (y > 0.5 ? 1 : 0)));
      setDrop(to);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      setDrop(null);
      if (to === null) return;
      const uid = pages[i].uid, set = tab.picked.includes(uid) ? tab.picked : [uid];
      window.addEventListener("click", (c) => (c.stopPropagation(), c.preventDefault()), { capture: true, once: true });
      void edit(tab.id, { op: "move", pages: set, to });
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };
  const from = Math.max(0, Math.floor(top / rh) - 1), to = Math.min(rows, Math.ceil((top + vh) / rh) + 1);
  const cells = [];
  for (let i = from * cols; i < Math.min(pages.length, to * cols); i++) {
    const p = pages[i], k = Math.min(tw / p.w, maxH / p.h), w = Math.max(1, Math.round(p.w * k)), h = Math.max(1, Math.round(p.h * k));
    const on = tab.picked.includes(p.uid);
    cells.push(
      <button key={p.uid} className={`thumb ${i === tab.view.page ? "now" : ""} ${on ? "picked" : ""}`} aria-label={`Page ${i + 1}${on ? ", selected" : ""}`} aria-current={i === tab.view.page ? "page" : undefined} data-thumb={i}
        style={{ left: 12 + (i % cols) * cw, top: Math.floor(i / cols) * rh, width: cw, height: rh }} onClick={(e) => click(e, i)} onPointerDown={(e) => grab(e, i)} onContextMenu={() => PHONE && patchTab(tab.id, { picked: [p.uid] })}>
        <span className="pic" style={{ width: w, height: h }}><Thumb doc={tab.id} page={p} w={w} h={h} /></span><span>{i + 1}</span>
      </button>,
    );
  }
  return (
    <>
      <PageTools tab={tab} />
      <div className="scroll thumbs" ref={box} onScroll={(e) => setTop(e.currentTarget.scrollTop)}>
        <div style={{ height: rows * rh, position: "relative" }}>
          {cells}
          {drop !== null && <div className="dropline" style={cols > 1 ? { left: 12 + (drop % cols) * cw, top: Math.floor(drop / cols) * rh, height: rh, width: 3 } : { left: 12, right: 12, top: drop * rh - 2, height: 3 }} />}
        </div>
      </div>
    </>
  );
}

function Outline({ tab }: { tab: Tab }) {
  const [file, setFile] = useState<OutlineNode[] | null>(null);
  useEffect(() => {
    call<OutlineNode[]>("outline", { doc: tab.id }).then(setFile).catch(fail);
  }, [tab.id, tab.state.pages.length, tab.state.pages[0]?.key]);
  const items = tab.state.outline ?? file;
  if (!items) return <div className="empty">Loading…</div>;
  return (
    <>
      <div className="panelbar"><Btn icon={<Pencil size={14} />} label="Edit contents" small onClick={async () => {
        const v = await ask<OutlineNode[]>("outline", { items, doc: tab.id });
        if (v) void edit(tab.id, { op: "setOutline", outline: v });
      }} /></div>
      {items.length ? <ul className="scroll tree" role="tree">{items.map((n, i) => <Node key={i} n={n} tab={tab} depth={0} />)}</ul> : <div className="empty">This document has no table of contents.</div>}
    </>
  );
}
function Node({ n, tab, depth }: { n: OutlineNode; tab: Tab; depth: number }) {
  const [open, setOpen] = useState(depth < 1);
  const page = n.page === null ? -1 : tab.state.pages.findIndex((p) => p.uid === n.page);
  return (
    <li role="treeitem" aria-expanded={n.children.length ? open : undefined}>
      <div className={`node ${page === tab.view.page ? "now" : ""}`} style={{ paddingLeft: depth * 14 }}>
        {n.children.length ? <button className="twist" aria-label={open ? "Collapse" : "Expand"} onClick={() => setOpen(!open)}><ChevronRight size={14} style={{ transform: open ? "rotate(90deg)" : undefined }} /></button> : <span className="twist" />}
        <button className="label" disabled={page < 0 && !n.uri} onClick={() => (page >= 0 ? goTo(tab.id, page) : n.uri && followLink(n.uri))}>{n.title || "Untitled"}</button>
        {page >= 0 && <span className="muted">{page + 1}</span>}
      </div>
      {open && n.children.length > 0 && <ul role="group">{n.children.map((c, i) => <Node key={i} n={c} tab={tab} depth={depth + 1} />)}</ul>}
    </li>
  );
}

function Marks({ tab }: { tab: Tab }) {
  const change = (id: number, title: string | null) => call<Bookmark[]>("edit_bookmark", { doc: tab.id, id, title }).then((marks) => patchTab(tab.id, { marks })).catch(fail);
  if (!tab.marks.length) return <div className="empty">No bookmarks yet. {PHONE ? "Use the menu above" : keyName("Press Ctrl+B")} to bookmark the page you are reading. Bookmarks stay in this app and do not change the file.</div>;
  return (
    <ul className="scroll list">
      {tab.marks.map((m) => (
        <li key={m.id} className={`node ${m.page === tab.view.page ? "now" : ""}`}>
          <button className="label" onClick={() => goTo(tab.id, m.page)}>{m.title}</button><span className="muted">{m.page + 1}</span>
          <Btn small icon={<Pencil size={13} />} tip="Rename" onClick={async () => { const t = await ask<string>("prompt", { title: "Rename bookmark", label: "Name", value: m.title, yes: "Rename" }); if (t?.trim()) void change(m.id, t); }} />
          <Btn small icon={<Trash2 size={13} />} tip="Remove" onClick={() => change(m.id, null)} />
        </li>
      ))}
    </ul>
  );
}

function Results({ tab }: { tab: Tab }) {
  const s = tab.search!;
  const box = useRef<HTMLDivElement>(null);
  const [top, setTop] = useState(0);
  const rh = 58;
  const order = useMemo(() => new Map(tab.state.pages.map((p, i) => [p.uid, i + 1])), [tab.state.pages]);
  useEffect(() => {
    const el = box.current;
    if (el && s.at >= 0 && (s.at * rh < el.scrollTop || (s.at + 1) * rh > el.scrollTop + el.clientHeight)) el.scrollTop = s.at * rh - el.clientHeight / 2;
  }, [s.at]);
  const from = Math.max(0, Math.floor(top / rh) - 3);
  return (
    <>
      <div className="panelbar muted" role="status">{s.done ? `${s.hits.length}${s.capped ? "+" : ""} ${s.hits.length === 1 ? "match" : "matches"}` : `${s.hits.length} so far, page ${s.searched} of ${s.total}`}</div>
      <div className="scroll" ref={box} onScroll={(e) => setTop(e.currentTarget.scrollTop)}>
        <div style={{ height: s.hits.length * rh, position: "relative" }}>
          {s.hits.slice(from, from + 40).map((h, i) => {
            const c = [...h.snippet];
            return (
              <button key={from + i} className={`result ${from + i === s.at ? "now" : ""}`} style={{ top: (from + i) * rh, height: rh }} onClick={() => showHit(tab.id, from + i)}>
                <span className="snip">{c.slice(0, h.a).join("")}<mark>{c.slice(h.a, h.b).join("")}</mark>{c.slice(h.b).join("")}</span><span className="muted">Page {order.get(h.uid) ?? "–"}</span>
              </button>
            );
          })}
        </div>
      </div>
    </>
  );
}
