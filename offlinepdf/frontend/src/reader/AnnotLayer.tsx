import { PHONE, pinch } from "../platform";
import { useEffect, useMemo, useRef, useState } from "react";
import { Trash2 } from "lucide-react";
import { ORIGIN } from "../api";
import { matrix, rectToPage, rectToView, toPage, toView } from "../geometry";
import { ask, edit, get, set, useStore } from "../store";
import type { Annot, Decor, Field, Geom, PageMeta, PageText, PageView, Rect, Tab } from "../types";
import { metas } from "./cache";
import { annotId, bounds, editable, fileKey, FONT, LINE, measure, put, remove, resize, shift } from "./annots";

interface Props { tab: Tab; page: PageView; geom: Geom; scale: number; meta: PageMeta | null; text: PageText | null }
const DRAW = ["ink", "marker", "rect", "ellipse", "line", "arrow", "text", "note", "image", "eraser", "sign"];

export const path = (s: number[]) => {
  if (s.length <= 2) return `M${s[0]} ${s[1]}l0.01 0`;
  let d = `M${s[0]} ${s[1]}`;
  for (let i = 2; i < s.length; i += 2) d += `L${s[i]} ${s[i + 1]}`;
  return d;
};
export function arrowHead(s: number[], w: number): string {
  const [x0, y0, x1, y1] = [s[0], s[1], s[s.length - 2], s[s.length - 1]];
  const a = Math.atan2(y1 - y0, x1 - x0), n = 6 + w * 3;
  const p = (d: number) => `${x1 - n * Math.cos(a + d)} ${y1 - n * Math.sin(a + d)}`;
  return `M${p(0.45)}L${x1} ${y1}L${p(-0.45)}`;
}

/** Draws one annotation in user space (y up). */
function Shape({ a, geom }: { a: Annot; geom: Geom }) {
  const [l, b, r, t] = a.rect, w = r - l, h = t - b, hw = a.width / 2;
  const stroke = { stroke: a.color, strokeWidth: a.width, fill: "none", strokeLinecap: "round" as const, strokeLinejoin: "round" as const };
  switch (a.kind) {
    case "highlight": return <g fill={a.color} style={{ mixBlendMode: "multiply" }}>{a.quads?.map((q, i) => <rect key={i} x={q[0]} y={q[1]} width={q[2] - q[0]} height={q[3] - q[1]} />)}</g>;
    case "underline":
    case "strikeout": return <g {...stroke}>{a.quads?.map((q, i) => <path key={i} d={markLine(q, a.turn, a.kind === "strikeout")} />)}</g>;
    case "ink": case "marker": return <g {...stroke} style={a.kind === "marker" ? { mixBlendMode: "multiply" } : undefined}>{a.strokes?.map((s, i) => <path key={i} d={path(s)} />)}</g>;
    case "line": case "arrow": return <g {...stroke}><path d={path(a.strokes![0])} />{a.kind === "arrow" && <path d={arrowHead(a.strokes![0], a.width)} />}</g>;
    case "rect": return <rect {...stroke} fill={a.fill ?? "none"} x={l + hw} y={b + hw} width={Math.max(0, w - a.width)} height={Math.max(0, h - a.width)} />;
    case "ellipse": return <ellipse {...stroke} fill={a.fill ?? "none"} cx={(l + r) / 2} cy={(b + t) / 2} rx={Math.max(0, w / 2 - hw)} ry={Math.max(0, h / 2 - hw)} />;
    case "note": return <g><rect x={l} y={b} width={w} height={h} rx={3} fill={a.color} stroke="#5a4a12" strokeWidth={0.7} /><path d={`M${l + 4} ${t - 6}h${w - 8}M${l + 4} ${t - 10}h${w - 8}M${l + 4} ${t - 14}h${(w - 8) * 0.6}`} stroke="#5a4a12" strokeWidth={1} /></g>;
    case "text": case "image": {
      // Upright in the orientation the page had when it was placed.
      const [ox, oy] = [[l, t], [l, b], [r, b], [r, t]][a.turn & 3];
      const m = [[1, 0, 0, -1], [0, 1, 1, 0], [-1, 0, 0, 1], [0, -1, -1, 0]][a.turn & 3];
      const [bw, bh] = a.turn % 2 ? [h, w] : [w, h];
      return (
        <g transform={`matrix(${m.join(" ")} ${ox} ${oy})`}>
          {a.kind === "image"
            ? <image href={`${ORIGIN}/image/${a.image}`} width={bw} height={bh} preserveAspectRatio="none" />
            : <>{a.fill && <rect width={bw} height={bh} fill={a.fill} />}<text fontSize={a.size} fontFamily={FONT} fill={a.color} xmlSpace="preserve">{(a.text ?? "").split("\n").map((s, i) => <tspan key={i} x={1} y={a.size * (0.95 + i * LINE)}>{s || " "}</tspan>)}</text></>}
        </g>
      );
    }
  }
  void geom;
  return null;
}
/** Line under or through one run of text, along its reading direction. */
export function markLine(q: Rect | number[], turn: number, mid: boolean): string {
  const [l, b, r, t] = q, k = mid ? 0.45 : 0.08;
  switch (turn & 3) {
    case 1: return `M${r - (r - l) * k} ${b}V${t}`;
    case 2: return `M${l} ${t - (t - b) * k}H${r}`;
    case 3: return `M${l + (r - l) * k} ${b}V${t}`;
    default: return `M${l} ${b + (t - b) * k}H${r}`;
  }
}

export function AnnotLayer({ tab, page, geom, scale, meta }: Props) {
  const tool = useStore((s) => s.tool), styles = useStore((s) => s.styles), selected = useStore((s) => s.selected);
  const mine = useMemo(() => tab.state.annots.filter((a) => a.page === page.uid), [tab.state.annots, page.uid]);
  const [live, setLive] = useState<Annot | null>(null);
  const [typing, setTyping] = useState<Annot | null>(null);
  const svg = useRef<SVGSVGElement>(null);
  const drag = useRef<{ from: [number, number]; base?: Annot; handle?: number; ids?: Set<string> } | null>(null);
  const gone = new Set(tab.state.removed.filter((r) => r[0] === page.uid).map((r) => r[1]));
  const stored = (meta?.annots ?? []).filter((f) => ![2, 16, 20].includes(f.subtype) && !gone.has(fileKey(f)) && !mine.some((a) => a.id === f.name) && !(f.flags & 2));
  const drawing = DRAW.includes(tool);

  const at = (e: { clientX: number; clientY: number }): [number, number] => {
    const b = svg.current!.getBoundingClientRect();
    return toPage(geom, ((e.clientX - b.left) / b.width) * page.w, ((e.clientY - b.top) / b.height) * page.h);
  };
  const make = (kind: Annot["kind"], rect: Rect, p: Partial<Annot> = {}): Annot => {
    const s = styles[kind] ?? styles.rect;
    return { id: annotId(), page: page.uid, kind, color: s.color, fill: s.fill, width: s.width, opacity: s.opacity, size: s.size, turn: geom.rot, rect, ...p };
  };
  /** Rect that is w x h as seen on screen, with its top-left at a point. */
  const boxAt = (p: [number, number], w: number, h: number): Rect => {
    const [vx, vy] = toView(geom, ...p);
    return rectToPage(geom, vx, vy, vx + w, vy + h);
  };

  const erase = (e: React.PointerEvent) => {
    for (const el of document.elementsFromPoint(e.clientX, e.clientY)) {
      const id = el.closest<SVGElement>("[data-annot]")?.dataset.annot;
      if (id && !drag.current!.ids!.has(id)) {
        drag.current!.ids!.add(id);
        void remove(tab.id, id);
      }
    }
  };
  const down = (e: React.PointerEvent) => {
    if (e.button !== 0 || !drawing || !e.isPrimary) return;
    e.stopPropagation();
    e.preventDefault();
    if (typing) return commit();
    const p = at(e);
    svg.current!.setPointerCapture(e.pointerId);
    if (tool === "eraser") {
      drag.current = { from: p, ids: new Set() };
      return erase(e);
    }
    if (tool === "text") return setTyping(make("text", boxAt(p, 60, styles.text.size * LINE), { text: "" }));
    if (tool === "note") return setTyping(make("note", boxAt(p, 20, 20), { text: "" }));
    if (tool === "image") {
      const im = get().image;
      if (!im) return;
      const w = Math.min(page.w * 0.35, im.w * 0.75);
      void put(tab.id, make("image", boxAt(p, w, (w * im.h) / im.w), { image: im.key }));
      return set({ tool: "select" });
    }
    drag.current = { from: p };
    if (tool === "ink" || tool === "marker") setLive(make(tool, [0, 0, 0, 0], { strokes: [[...p]] }));
  };
  const move = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    if (pinch.on) return setLive(null), void (drag.current = null);
    if (d.ids) return erase(e);
    const p = at(e);
    if (d.base) return setLive(transform(d.base, d.from, p, d.handle, geom, e.shiftKey));
    if (tool === "ink" || tool === "marker") {
      // Pen digitisers report several points per event.
      const evs = (e.nativeEvent as PointerEvent).getCoalescedEvents?.() ?? [];
      const pts = (evs.length ? evs : [e]).flatMap((x) => at(x).map((v) => Math.round(v * 100) / 100));
      setLive((a) => a && { ...a, strokes: [[...a.strokes![0], ...pts]] });
    } else {
      let q = p;
      if (e.shiftKey && (tool === "rect" || tool === "ellipse")) {
        const n = Math.max(Math.abs(p[0] - d.from[0]), Math.abs(p[1] - d.from[1]));
        q = [d.from[0] + n * Math.sign(p[0] - d.from[0]), d.from[1] + n * Math.sign(p[1] - d.from[1])];
      }
      const kind = (tool === "sign" ? "rect" : tool) as Annot["kind"], s = [...d.from, ...q];
      setLive((a) => make(kind, kind === "line" || kind === "arrow" ? bounds([s], 8 + styles[kind].width * 3) : bounds([s]), { id: a?.id ?? annotId(), strokes: kind === "line" || kind === "arrow" ? [s] : undefined }));
    }
  };
  const up = () => {
    const d = drag.current;
    drag.current = null;
    if (live) {
      let a = live;
      if (a.kind === "ink" || a.kind === "marker") a = d?.base ? a : { ...a, rect: bounds(a.strokes!, a.width / 2 + 1) };
      const tiny = !d?.base && a.kind !== "ink" && a.kind !== "marker" && a.rect[2] - a.rect[0] < 3 && a.rect[3] - a.rect[1] < 3;
      if (tool === "sign") {
        // Only a place for the signature, not an annotation.
        setLive(null);
        if (tiny) return;
        set({ tool: "select" });
        return void ask("sign", { doc: tab.id, place: { page: page.uid, rect: a.rect, turn: geom.rot } });
      }
      if (!tiny && a !== d?.base) void put(tab.id, a).then(() => setLive(null));
      else setLive(null);
    }
  };
  const commit = () => {
    const a = typing;
    setTyping(null);
    if (!a) return;
    const existed = mine.some((x) => x.id === a.id) || stored.some((x) => x.name === a.id);
    if (!a.text?.trim() && a.kind === "text") return void (existed && remove(tab.id, a.id));
    if (!existed || JSON.stringify(mine.find((x) => x.id === a.id)) !== JSON.stringify(a)) void put(tab.id, a);
    if (a.kind === "text" || a.kind === "note") set({ tool: "select" });
  };
  const grab = (e: React.PointerEvent, a: Annot, id: string, handle?: number) => {
    if (tool !== "select" || e.button !== 0) return;
    e.stopPropagation();
    set({ selected: id });
    svg.current!.setPointerCapture(e.pointerId);
    drag.current = { from: at(e), base: a, handle };
  };
  useEffect(() => setTyping(null), [tool === "select" ? "" : tool]);

  const sel = live && drag.current?.base ? live : mine.find((a) => a.id === selected) ?? null;
  const storedSel = stored.find((f) => `${page.uid}:${fileKey(f)}` === selected);
  const box = sel?.rect ?? storedSel?.rect;
  const canResize = sel && ["rect", "ellipse", "image", "ink", "marker"].includes(sel.kind);
  const list = mine.map((a) => (live && a.id === live.id ? live : a)).filter((a) => a.id !== typing?.id);
  if (live && !list.some((a) => a.id === live.id)) list.push(live);

  return (
    <>
      <svg ref={svg} className={`annots ${drawing ? "drawing" : ""}`} viewBox={`0 0 ${page.w} ${page.h}`} onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={() => (setLive(null), (drag.current = null))}>
        <g transform={matrix(geom)}>
          {stored.map((f) => {
            const own = editable(f, page.uid), id = `${page.uid}:${fileKey(f)}`;
            return (
              <rect key={id} data-annot={id} className="annot stored" x={f.rect[0]} y={f.rect[1]} width={f.rect[2] - f.rect[0]} height={f.rect[3] - f.rect[1]}
                onPointerDown={(e) => {
                  if (tool !== "select") return;
                  if (own) grab(e, own, own.id);
                  else (e.stopPropagation(), set({ selected: id }));
                  if (own) set({ selected: id });
                }}
                onDoubleClick={() => own && (own.kind === "text" || own.kind === "note") && setTyping(own)}><title>{f.contents}</title></rect>
            );
          })}
          {list.map((a) => (
            <g key={a.id} data-annot={a.id} className={`annot ${a.id === selected ? "chosen" : ""} ${a.kind === "highlight" ? "soft" : ""}`} opacity={a.opacity} onPointerDown={(e) => grab(e, a, a.id)} onDoubleClick={() => (a.kind === "text" || a.kind === "note") && setTyping(a)}>
              {["ink", "marker", "line", "arrow"].includes(a.kind) && <path className="hitarea" d={a.strokes!.map(path).join("")} strokeWidth={Math.max(a.width, PHONE ? 20 / scale : 10)} />}
              {["rect", "ellipse", "text", "underline", "strikeout"].includes(a.kind) && <rect className="hitarea" x={a.rect[0]} y={a.rect[1]} width={a.rect[2] - a.rect[0]} height={a.rect[3] - a.rect[1]} strokeWidth={6} />}
              <Shape a={a} geom={geom} />
              {a.text && a.kind !== "text" && <title>{a.text}</title>}
            </g>
          ))}
          {box && !typing && <rect className="selbox" x={box[0] - 2} y={box[1] - 2} width={box[2] - box[0] + 4} height={box[3] - box[1] + 4} vectorEffect="non-scaling-stroke" />}
          {canResize && !typing && [0, 1, 2, 3].map((i) => {
            const n = (PHONE ? 11 : 5) / scale, hx = i % 2 ? sel.rect[2] : sel.rect[0], hy = i > 1 ? sel.rect[3] : sel.rect[1];
            return <rect key={i} className="handle" x={hx - n} y={hy - n} width={n * 2} height={n * 2} onPointerDown={(e) => grab(e, sel, sel.id, i)} />;
          })}
          {sel && (sel.kind === "line" || sel.kind === "arrow") && [0, 1].map((i) => <circle key={i} className="handle" cx={sel.strokes![0][i ? 2 : 0]} cy={sel.strokes![0][i ? 3 : 1]} r={(PHONE ? 11 : 5) / scale} onPointerDown={(e) => grab(e, sel, sel.id, 10 + i)} />)}
        </g>
      </svg>
      {box && !typing && tool === "select" && <SelBar x={rectToView(geom, box)} scale={scale} onDelete={() => void remove(tab.id, selected!)} note={storedSel?.contents || (sel?.kind !== "text" ? sel?.text : "") || ""} />}
      {typing && <Editor a={typing} geom={geom} scale={scale} onText={(text) => {
        if (typing.kind === "note") return setTyping({ ...typing, text });
        const [w, h] = measure(text, typing.size);
        const v = rectToView(geom, typing.rect);
        setTyping({ ...typing, text, rect: typing.turn === geom.rot ? rectToPage(geom, v.x, v.y, v.x + w, v.y + h) : typing.rect });
      }} onDone={commit} />}
    </>
  );
}

function transform(a: Annot, from: [number, number], to: [number, number], handle: number | undefined, geom: Geom, free: boolean): Annot {
  const dx = to[0] - from[0], dy = to[1] - from[1];
  if (Math.abs(dx) + Math.abs(dy) < 1.2) return a;
  if (handle === undefined) return shift(a, dx, dy);
  if (handle >= 10) {
    const s = [...a.strokes![0]], i = handle === 10 ? 0 : 2;
    s[i] += dx;
    s[i + 1] += dy;
    return { ...a, strokes: [s], rect: bounds([s], 8 + a.width * 3) };
  }
  const r = [...a.rect] as Rect, xi = handle % 2 ? 2 : 0, yi = handle > 1 ? 3 : 1;
  r[xi] += dx;
  r[yi] += dy;
  if (a.kind === "image" && !free) {
    // Keep a signature's proportions unless Shift is held.
    const k = (a.rect[3] - a.rect[1]) / (a.rect[2] - a.rect[0]), h = Math.abs(r[2] - r[0]) * k;
    if (yi === 3) r[3] = r[1] + h; else r[1] = r[3] - h;
  }
  void geom;
  const min = 6;
  if (r[2] - r[0] < min) r[xi] = xi ? r[0] + min : r[2] - min;
  if (r[3] - r[1] < min) r[yi] = yi === 3 ? r[1] + min : r[3] - min;
  return resize(a, r);
}

function SelBar({ x, scale, onDelete, note }: { x: { x: number; y: number; w: number; h: number }; scale: number; onDelete: () => void; note: string }) {
  return (
    <div className="selbar" style={{ left: x.x * scale, top: (x.y + x.h) * scale + 8 }} onPointerDown={(e) => e.stopPropagation()}>
      {note && <span className="selnote">{note}</span>}
      <button onClick={onDelete} title="Delete (Del)" aria-label="Delete annotation"><Trash2 size={15} /></button>
    </div>
  );
}

function Editor({ a, geom, scale, onText, onDone }: { a: Annot; geom: Geom; scale: number; onText: (t: string) => void; onDone: () => void }) {
  const v = rectToView(geom, a.rect);
  const note = a.kind === "note";
  const ref = useRef<HTMLTextAreaElement>(null);
  useEffect(() => {
    const t = setTimeout(() => ref.current?.focus(), 0);
    return () => clearTimeout(t);
  }, []);
  return (
    <textarea ref={ref} className={note ? "note-edit" : "text-edit"} aria-label={note ? "Note text" : "Text"} value={a.text} spellCheck={false} placeholder={note ? "Write a note" : ""}
      style={note ? { left: v.x * scale, top: (v.y + v.h) * scale + 4 } : { left: v.x * scale, top: v.y * scale, width: Math.max(v.w + a.size, 40) * scale, height: Math.max(v.h, a.size * LINE) * scale + 2, fontSize: a.size * scale, lineHeight: LINE, color: a.color, fontFamily: FONT }}
      onChange={(e) => onText(e.target.value)} onBlur={onDone} onPointerDown={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape" || (e.key === "Enter" && e.ctrlKey)) e.currentTarget.blur();
      }} />
  );
}

export function fillTokens(s: string, index: number, count: number, title: string) {
  return s.replaceAll("{page}", String(index + 1)).replaceAll("{pages}", String(count)).replaceAll("{title}", title).replaceAll("{date}", new Date().toLocaleDateString());
}
/** Same positions as `document-editor` uses when saving. */
export function DecorLayer({ decor, page, index, count, title }: { decor: Decor | null; page: PageView; index: number; count: number; title: string }) {
  if (!decor) return null;
  const skip = decor.skip_first && index === 0, m = 36, w = decor.watermark;
  const row = (b: Decor["header"], y: number) => (["left", "center", "right"] as const).map((k) => b[k] && <text key={k} x={k === "left" ? m : k === "center" ? page.w / 2 : page.w - m} y={y} textAnchor={k === "left" ? "start" : k === "center" ? "middle" : "end"}>{fillTokens(b[k], index, count, title)}</text>);
  return (
    <svg className="marks" viewBox={`0 0 ${page.w} ${page.h}`} aria-hidden fontFamily={FONT}>
      {w?.text && <text x={page.w / 2} y={page.h / 2} dy="0.35em" fontSize={w.size} fill={w.color} opacity={w.opacity} textAnchor="middle" fontWeight="bold" transform={`rotate(${-w.angle} ${page.w / 2} ${page.h / 2})`}>{w.text}</text>}
      {!skip && <g fontSize={decor.size} fill={decor.color}>{row(decor.header, 24 + decor.size * 0.35)}{row(decor.footer, page.h - 24 + decor.size * 0.35)}</g>}
    </svg>
  );
}

// ---- forms ---------------------------------------------------------------------------------------------------
const READONLY = 1, MULTILINE = 1 << 12, PASSWORD = 1 << 13;
export function FormLayer({ tab, page, geom, scale, active }: { tab: Tab; page: PageView; geom: Geom; scale: number; active: boolean }) {
  const tool = useStore((s) => s.tool);
  const [meta, setMeta] = useState<PageMeta | null>(null);
  useEffect(() => {
    if (!active || !page.key.startsWith("0.")) return;
    let on = true;
    void metas.get(tab.id, page.uid, page.key).then((m) => on && setMeta(m)).catch(() => undefined);
    return () => void (on = false);
  }, [active, tab.id, page.uid, page.key]);
  const fields = meta?.annots.filter((a) => a.field?.name && [2, 3, 4, 5, 6].includes(a.field.kind) && !(a.flags & 2)) ?? [];
  if (!fields.length || (tool !== "select" && tool !== "hand")) return null;
  return (
    <>
      {fields.map((a) => {
        const r = rectToView(geom, a.rect);
        return <FieldInput key={a.index} doc={tab.id} f={a.field!} value={tab.state.form[a.field!.name]} style={{ left: r.x * scale, top: r.y * scale, width: r.w * scale, height: r.h * scale }} px={Math.min(12, r.h * 0.7) * scale} />;
      })}
    </>
  );
}
function FieldInput({ doc, f, value, style, px }: { doc: number; f: Field; value: string | undefined; style: React.CSSProperties; px: number }) {
  const initial = value ?? f.value;
  const [v, setV] = useState(initial);
  useEffect(() => setV(initial), [initial]);
  const send = (x: string) => x !== initial && void edit(doc, { op: "setForm", name: f.name, value: x });
  const common = { className: `field ${value !== undefined ? "changed" : ""}`, "aria-label": f.name, title: f.name, disabled: !!(f.flags & READONLY), onPointerDown: (e: React.PointerEvent) => e.stopPropagation() };
  const st = { ...style, fontSize: px };
  if (f.kind === 2 || f.kind === 3) {
    const on = value === undefined ? f.checked : value === (f.export || "Yes");
    return (
      <button {...common} style={st} role={f.kind === 2 ? "checkbox" : "radio"} aria-checked={on} onClick={() => send(on && f.kind === 2 ? "Off" : f.export || "Yes")}>
        {value !== undefined && on ? (f.kind === 2 ? "✓" : "●") : ""}
      </button>
    );
  }
  if (f.kind === 4 || f.kind === 5) {
    return <select {...common} style={st} value={v} onChange={(e) => (setV(e.target.value), send(e.target.value))}>{!f.options.includes(v) && <option value={v}>{v}</option>}{f.options.map((o) => <option key={o}>{o}</option>)}</select>;
  }
  const p = { ...common, style: st, value: v, spellCheck: false, onChange: (e: { target: { value: string } }) => setV(e.target.value), onBlur: () => send(v) };
  return f.flags & MULTILINE ? <textarea {...p} /> : <input {...p} type={f.flags & PASSWORD ? "password" : "text"} />;
}
