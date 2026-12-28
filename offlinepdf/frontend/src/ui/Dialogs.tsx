import { useEffect, useRef, useState } from "react";
import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Plus, Trash2 } from "lucide-react";
import { tabMenu } from "../App";
import { call, fetchPage } from "../api";
import { SignaturePad } from "../reader/Signature";
import { edit, fail, tabOf, useStore, type Dialog } from "../store";
import type { Decor, DocRow, OutlineNode } from "../types";
import { size, when } from "./bits";
import { extraDialogs } from "./extra";

export function Dialogs() {
  const list = useStore((s) => s.dialogs);
  return <>{list.map((d) => (d.kind === "tabmenu" ? <TabMenu key={d.id} d={d} /> : <Modal key={d.id} d={d} />))}</>;
}
function TabMenu({ d }: { d: Dialog }) {
  const { id, x, y } = d.props as { id: number; x: number; y: number };
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => ref.current?.querySelector<HTMLElement>("button:not(:disabled)")?.focus(), []);
  if (!tabOf(id)) return null;
  return (
    <div className="veil clear" onPointerDown={() => d.done(null)} onKeyDown={(e) => {
      if (e.key === "Escape") d.done(null);
      const n = e.key === "ArrowDown" ? "nextElementSibling" : e.key === "ArrowUp" ? "previousElementSibling" : null;
      if (n) (document.activeElement?.[n] as HTMLElement)?.focus();
    }}>
      <div ref={ref} className="pop fixed" role="menu" style={{ left: Math.min(x, innerWidth - 220), top: y }} onPointerDown={(e) => e.stopPropagation()}>
        {tabMenu(id).map((m) => <button key={m.label} role="menuitem" className="item" disabled={m.off} onClick={() => (d.done(null), void m.run())}>{m.label}</button>)}
      </div>
    </div>
  );
}

function Modal({ d }: { d: Dialog }) {
  const box = useRef<HTMLDivElement>(null);
  const back = useRef(document.activeElement as HTMLElement | null);
  useEffect(() => {
    (box.current?.querySelector<HTMLElement>("[autofocus], [data-focus], input:not([type=hidden]), .primary") ?? box.current)?.focus();
    return () => back.current?.focus?.();
  }, []);
  const key = (e: React.KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Escape") d.done(null);
    if (e.key === "Tab") {
      const f = [...box.current!.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled), select, textarea, [tabindex='0']")];
      if (e.shiftKey ? document.activeElement === f[0] : document.activeElement === f[f.length - 1]) (e.preventDefault(), f[e.shiftKey ? f.length - 1 : 0]?.focus());
    }
  };
  const Body = BODIES[d.kind] ?? extraDialogs[d.kind];
  return (
    <div className="veil" onKeyDown={key}>
      <div ref={box} className={`modal ${d.kind}`} role="dialog" aria-modal="true" tabIndex={-1}>{Body && <Body p={d.props} done={d.done} />}</div>
    </div>
  );
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Body = (x: { p: any; done: (v: unknown) => void }) => React.ReactNode;
const Actions = ({ children }: { children: React.ReactNode }) => <div className="actions"><span className="grow" />{children}</div>;
export { Actions };

const BODIES: Record<string, Body> = {
  confirm: ({ p, done }) => <><h2>{p.title}</h2><p className="wrap">{p.body}</p><Actions><button className="btn" onClick={() => done(p.no ? false : null)}>{p.no ?? "Cancel"}</button><button className={`btn ${p.danger ? "danger" : "primary"}`} data-focus onClick={() => done(true)}>{p.yes}</button></Actions></>,
  unsaved: ({ p, done }) => <><h2>Save your edits to {p.name}?</h2><p>If you do not save, the edits are lost.</p><div className="actions"><button className="btn danger" onClick={() => done("discard")}>Do not save</button><span className="grow" /><button className="btn" onClick={() => done(null)}>Cancel</button><button className="btn primary" data-focus onClick={() => done("save")}>Save</button></div></>,
  prompt: function Prompt({ p, done }) {
    const [v, setV] = useState(p.value ?? "");
    return <form onSubmit={(e) => (e.preventDefault(), done(v))}><h2>{p.title}</h2><label className="stack">{p.label}<input type="text" data-focus value={v} onFocus={(e) => e.target.select()} onChange={(e) => setV(e.target.value)} /></label><Actions><button type="button" className="btn" onClick={() => done(null)}>Cancel</button><button className="btn primary" disabled={!p.optional && !v.trim()}>{p.yes}</button></Actions></form>;
  },
  password: function Pw({ p, done }) {
    const [v, setV] = useState("");
    return <form onSubmit={(e) => (e.preventDefault(), done(v))}><h2>Password needed</h2><p className="wrap">{p.name} is protected.</p><label className="stack">Password<input type="password" data-focus autoComplete="off" value={v} onChange={(e) => setV(e.target.value)} aria-invalid={p.wrong} /></label>{p.wrong && <p className="bad" role="alert">That password did not work. Check capital letters and try again.</p>}<Actions><button type="button" className="btn" onClick={() => done(null)}>Cancel</button><button className="btn primary" disabled={!v}>Open</button></Actions></form>;
  },
  signature: ({ done }) => <SignaturePad done={done} />,
  keys: ({ done }) => <><h2>Keyboard shortcuts</h2><div className="keys">{KEYS.map(([k, t]) => <div key={k}><kbd>{k}</kbd><span>{t}</span></div>)}</div><Actions><button className="btn primary" onClick={() => done(null)}>Close</button></Actions></>,
  info: Info,
  crop: Crop,
  decor: DecorForm,
  outline: OutlineEditor,
};
const KEYS = [["Ctrl+O", "Open"], ["Ctrl+S", "Save"], ["Ctrl+Shift+S", "Save as"], ["Ctrl+P", "Print"], ["Ctrl+W", "Close tab"], ["Ctrl+Shift+T", "Reopen closed tab"], ["Ctrl+Tab", "Next tab"], ["Ctrl+F", "Find"], ["F3 / Shift+F3", "Next / previous match"], ["Left / Right", "Previous / next page"], ["Home / End", "First / last page"], ["Space", "Scroll a screen"], ["Ctrl++ / Ctrl+-", "Zoom"], ["Ctrl+0", "Fit width"], ["Ctrl+1", "Fit page"], ["Ctrl+2", "Actual size"], ["Ctrl+R", "Rotate right"], ["Ctrl+B", "Bookmark page"], ["Ctrl+Z / Ctrl+Y", "Undo / redo"], ["Ctrl+C", "Copy selected text"], ["V H P T N E", "Select, hand, pen, text, note, eraser"], ["F4", "Side panel"], ["Ctrl+H", "Reading mode"], ["F5", "Present"], ["F11", "Full screen"], ["F1", "This list"]];

interface InfoData { pages: number; version: number; encrypted: boolean; permissions: number; meta: Record<string, string>; row: DocRow; path: string }
const pdfDate = (s?: string) => (s ? s.replace(/^D:(\d{4})(\d\d)?(\d\d)?(\d\d)?(\d\d)?.*/, (_, y, m, d, h, i) => `${y}-${m ?? "01"}-${d ?? "01"}${h ? ` ${h}:${i ?? "00"}` : ""}`) : "");
const EDITABLE = ["Title", "Author", "Subject", "Keywords"];
function Info({ p, done }: { p: { doc: number }; done: (v: unknown) => void }) {
  const [d, setD] = useState<InfoData | null>(null), [m, setM] = useState<Record<string, string>>({});
  const tab = useStore((s) => s.tabs.find((t) => t.id === p.doc));
  useEffect(() => {
    call<InfoData>("document_info", { doc: p.doc }).then((x) => {
      setD(x);
      setM({ ...Object.fromEntries(EDITABLE.map((k) => [k, x.meta[k] ?? ""])), ...tab?.state.meta });
    }).catch((e) => (fail(e), done(null)));
  }, []);
  if (!d) return <p>Reading…</p>;
  const allow: [number, string][] = [[4, "Print"], [8, "Change content"], [16, "Copy text"], [32, "Annotate"], [256, "Fill in forms"], [1024, "Rearrange pages"]];
  const before = { ...Object.fromEntries(EDITABLE.map((k) => [k, d.meta[k] ?? ""])), ...tab?.state.meta };
  const changed = EDITABLE.some((k) => m[k] !== before[k]);
  const p0 = tab?.state.pages[tab.view.page];
  return (
    <form onSubmit={async (e) => { e.preventDefault(); if (!changed || (await edit(p.doc, { op: "setMeta", meta: m }))) done(null); }}>
      <h2>Document properties</h2>
      <div className="grid2">{EDITABLE.map((k) => <label key={k}>{k}<input type="text" value={m[k]} onChange={(e) => setM({ ...m, [k]: e.target.value })} /></label>)}</div>
      <dl>
        <dt>File</dt><dd className="wrap">{d.path}</dd>
        <dt>Size</dt><dd>{size(d.row.size)}, {tab?.state.pages.length} pages{p0 && `, this page ${(p0.w / 72 * 25.4).toFixed(0)} × ${(p0.h / 72 * 25.4).toFixed(0)} mm`}</dd>
        <dt>Created</dt><dd>{pdfDate(d.meta.CreationDate) || when(d.row.created)}</dd>
        <dt>Changed</dt><dd>{pdfDate(d.meta.ModDate) || when(d.row.mtime)}</dd>
        <dt>Made with</dt><dd>{[d.meta.Creator, d.meta.Producer].filter(Boolean).join(", ") || "Not stated"}</dd>
        <dt>PDF version</dt><dd>{(d.version / 10).toFixed(1)}</dd>
        <dt>Security</dt><dd>{d.encrypted ? <>Encrypted. Allowed: {allow.filter((a) => d.permissions & a[0]).map((a) => a[1]).join(", ") || "viewing only"}</> : "None"}</dd>
      </dl>
      <Actions><button type="button" className="btn" onClick={() => done(null)}>{changed ? "Cancel" : "Close"}</button>{changed && <button className="btn primary">Apply</button>}</Actions>
    </form>
  );
}

function Crop({ p, done }: { p: { tab: number; uid: number; what: string }; done: (v: unknown) => void }) {
  const page = tabOf(p.tab)!.state.pages.find((x) => x.uid === p.uid)!;
  const [m, setM] = useState([0, 0, 0, 0]), [all, setAll] = useState(false);
  const k = Math.min(300 / page.w, 340 / page.h);
  const bad = page.w - m[0] - m[2] < 5 || page.h - m[1] - m[3] < 5;
  return (
    <form onSubmit={(e) => (e.preventDefault(), done({ margins: m.map((v) => Math.max(0, v)), all }))}>
      <h2>Crop {p.what}</h2><p className="muted">Hides the margins. The content stays in the file and the crop can be removed later.</p>
      <div className="cropper">
        <CropPreview tab={p.tab} uid={p.uid} w={Math.round(page.w * k)} h={Math.round(page.h * k)} m={bad ? [0, 0, 0, 0] : m.map((v) => v * k)} onChange={(v) => setM(v.map((x) => Math.round(x / k)))} />
        <div className="stack">{["Left", "Top", "Right", "Bottom"].map((n, i) => <label key={n}>{n} (points)<input type="number" min={0} value={m[i]} onChange={(e) => setM(m.map((v, j) => (j === i ? +e.target.value || 0 : v)))} /></label>)}<label className="check"><input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} /> Every page</label></div>
      </div>
      <div className="actions"><button type="button" className="btn" onClick={() => done({ margins: null, all })}>Remove crop</button><span className="grow" /><button type="button" className="btn" onClick={() => done(null)}>Cancel</button><button className="btn primary" disabled={bad || !m.some((v) => v > 0)}>Crop</button></div>
    </form>
  );
}
function CropPreview({ tab, uid, w, h, m, onChange }: { tab: number; uid: number; w: number; h: number; m: number[]; onChange: (m: number[]) => void }) {
  const c = useRef<HTMLCanvasElement>(null), box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const stop = new AbortController();
    void fetchPage({ doc: tab, uid, w: w * 2, h: h * 2, prio: 1, signal: stop.signal }).then((p) => {
      if (!c.current) return;
      [c.current.width, c.current.height] = [p.bitmap.width, p.bitmap.height];
      c.current.getContext("bitmaprenderer")!.transferFromImageBitmap(p.bitmap);
    }).catch(() => undefined);
    return () => stop.abort();
  }, []);
  const drag = (e: React.PointerEvent) => {
    const b = box.current!.getBoundingClientRect(), x0 = e.clientX - b.left, y0 = e.clientY - b.top;
    const move = (v: PointerEvent) => {
      const x = Math.max(0, Math.min(w, v.clientX - b.left)), y = Math.max(0, Math.min(h, v.clientY - b.top));
      if (Math.abs(x - x0) > 8 && Math.abs(y - y0) > 8) onChange([Math.min(x, x0), Math.min(y, y0), w - Math.max(x, x0), h - Math.max(y, y0)]);
    };
    const up = () => (removeEventListener("pointermove", move), removeEventListener("pointerup", up));
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
  };
  return <div ref={box} className="croparea" style={{ width: w, height: h }} onPointerDown={drag}><canvas ref={c} style={{ width: w, height: h }} /><div className="cropbox" style={{ left: m[0], top: m[1], right: m[2], bottom: m[3] }} /></div>;
}

function DecorForm({ p, done }: { p: { decor: Decor | null }; done: (v: unknown) => void }) {
  const blank = { left: "", center: "", right: "" };
  const [d, setD] = useState<Decor>(p.decor ?? { header: blank, footer: { ...blank }, size: 9, color: "#444444", watermark: null, background: null, skip_first: false });
  const wm = d.watermark ?? { text: "", color: "#c8372d", opacity: 0.18, size: 64, angle: 45 };
  const band = (k: "header" | "footer", name: string) => <fieldset><legend>{name}</legend><div className="grid3">{(["left", "center", "right"] as const).map((s) => <label key={s}>{s[0].toUpperCase() + s.slice(1)}<input type="text" value={d[k][s]} onChange={(e) => setD({ ...d, [k]: { ...d[k], [s]: e.target.value } })} /></label>)}</div></fieldset>;
  const empty = ![...Object.values(d.header), ...Object.values(d.footer)].some((x) => x.trim()) && !wm.text.trim() && !d.background;
  return (
    <form onSubmit={(e) => (e.preventDefault(), done({ decor: empty ? null : { ...d, watermark: wm.text.trim() ? wm : null } }))}>
      <h2>Header, footer and watermark</h2>
      {band("header", "Header")}{band("footer", "Footer")}
      <p className="muted">Use {"{page}"}, {"{pages}"}, {"{title}"} or {"{date}"}. <button type="button" className="textbtn" onClick={() => setD({ ...d, footer: { ...d.footer, center: "{page} / {pages}" } })}>Add page numbers</button></p>
      <div className="row"><label>Size<input type="number" min={5} max={40} value={d.size} onChange={(e) => setD({ ...d, size: +e.target.value || 9 })} /></label><label>Color<input type="color" value={d.color} onChange={(e) => setD({ ...d, color: e.target.value })} /></label><label className="check"><input type="checkbox" checked={d.skip_first} onChange={(e) => setD({ ...d, skip_first: e.target.checked })} /> Not on the first page</label></div>
      <fieldset><legend>Watermark</legend><div className="row"><label className="grow">Text<input type="text" value={wm.text} placeholder="Draft" onChange={(e) => setD({ ...d, watermark: { ...wm, text: e.target.value } })} /></label><label>Size<input type="number" min={8} max={300} value={wm.size} onChange={(e) => setD({ ...d, watermark: { ...wm, size: +e.target.value || 64 } })} /></label><label>Angle<input type="number" min={-180} max={180} value={wm.angle} onChange={(e) => setD({ ...d, watermark: { ...wm, angle: +e.target.value || 0 } })} /></label><label>Opacity %<input type="number" min={2} max={100} value={Math.round(wm.opacity * 100)} onChange={(e) => setD({ ...d, watermark: { ...wm, opacity: (+e.target.value || 18) / 100 } })} /></label><label>Color<input type="color" value={wm.color} onChange={(e) => setD({ ...d, watermark: { ...wm, color: e.target.value } })} /></label></div></fieldset>
      <div className="row"><label className="check"><input type="checkbox" checked={!!d.background} onChange={(e) => setD({ ...d, background: e.target.checked ? "#fff8e7" : null })} /> Page background</label>{d.background && <input type="color" aria-label="Background color" value={d.background} onChange={(e) => setD({ ...d, background: e.target.value })} />}</div>
      <div className="actions">{p.decor && <button type="button" className="btn" onClick={() => done({ decor: null })}>Remove all</button>}<span className="grow" /><button type="button" className="btn" onClick={() => done(null)}>Cancel</button><button className="btn primary">Apply</button></div>
    </form>
  );
}

interface Flat { title: string; page: number | null; depth: number; uri?: string | null }
const flatten = (v: OutlineNode[], depth = 0): Flat[] => v.flatMap((n) => [{ title: n.title, page: n.page, depth, uri: n.uri }, ...flatten(n.children, depth + 1)]);
export function nest(v: Flat[]): OutlineNode[] {
  const root: OutlineNode[] = [], path: OutlineNode[][] = [root];
  for (const f of v) {
    const d = Math.min(f.depth, path.length - 1);
    const n: OutlineNode = { title: f.title, page: f.page, uri: f.uri ?? null, children: [] };
    path[d].push(n);
    path.length = d + 1;
    path.push(n.children);
  }
  return root;
}
function OutlineEditor({ p, done }: { p: { items: OutlineNode[]; doc: number }; done: (v: unknown) => void }) {
  const tab = tabOf(p.doc)!;
  const [v, setV] = useState<Flat[]>(() => flatten(p.items));
  const put = (i: number, x: Partial<Flat>) => setV(v.map((f, j) => (j === i ? { ...f, ...x } : f)));
  const swap = (i: number, j: number) => { if (j < 0 || j >= v.length) return; const w = [...v]; [w[i], w[j]] = [w[j], w[i]]; setV(w); };
  return (
    <form onSubmit={(e) => (e.preventDefault(), done(nest(v)))}>
      <h2>Edit contents</h2>
      <div className="rows">
        {v.length === 0 && <p className="muted">No entries yet.</p>}
        {v.map((f, i) => (
          <div key={i} className="row tight" style={{ paddingLeft: f.depth * 18 }}>
            <input type="text" className="grow" aria-label="Title" value={f.title} onChange={(e) => put(i, { title: e.target.value })} />
            <input type="number" aria-label="Page" min={1} max={tab.state.pages.length} value={f.page === null ? "" : tab.state.pages.findIndex((x) => x.uid === f.page) + 1 || ""} onChange={(e) => put(i, { page: tab.state.pages[+e.target.value - 1]?.uid ?? null })} />
            {([[<ArrowLeft size={13} />, "Move out", () => put(i, { depth: Math.max(0, f.depth - 1) })], [<ArrowRight size={13} />, "Move in", () => put(i, { depth: Math.min(f.depth + 1, (v[i - 1]?.depth ?? -1) + 1) })], [<ArrowUp size={13} />, "Move up", () => swap(i, i - 1)], [<ArrowDown size={13} />, "Move down", () => swap(i, i + 1)], [<Trash2 size={13} />, "Remove", () => setV(v.filter((_, j) => j !== i))]] as [React.ReactNode, string, () => void][]).map(([ic, t, f2]) => <button key={t} type="button" className="btn icon small" title={t} aria-label={t} onClick={f2}>{ic}</button>)}
          </div>
        ))}
      </div>
      <div className="actions"><button type="button" className="btn" onClick={() => setV([...v, { title: "New entry", page: tab.state.pages[tab.view.page].uid, depth: 0 }])}><Plus size={14} /><span>Add entry for page {tab.view.page + 1}</span></button><span className="grow" /><button type="button" className="btn" onClick={() => done(null)}>Cancel</button><button className="btn primary">Apply</button></div>
    </form>
  );
}
BODIES.filedetails = ({ p, done }) => {
  const r = p.r as DocRow;
  return <><h2 className="wrap">{r.name}</h2><dl>{([["Folder", r.path.slice(0, -r.name.length - 1)], ["Type", r.kind.toUpperCase()], ["Size", `${size(r.size)} (${r.size.toLocaleString()} bytes)`], ["Pages", r.pages ?? "Not read yet"], ["Title", r.title || "None"], ["Created", when(r.created)], ["Changed", when(r.mtime)], ["Last opened", when(r.opened) || "Never"], ["Added", when(r.added)], ["Tags", r.tags.join(", ") || "None"], ["Text searchable", r.indexed ? "Yes" : "No"]] as [string, React.ReactNode][]).map(([a, b]) => [<dt key={a}>{a}</dt>, <dd key={a + "v"} className="wrap">{b}</dd>])}</dl><Actions><button className="btn primary" onClick={() => done(null)}>Close</button></Actions></>;
};
