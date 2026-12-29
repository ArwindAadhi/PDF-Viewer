import { pick, pickSave } from "../files";
import { useEffect, useRef, useState } from "react";
import { call, channel, errorOf, fetchPage, newId } from "../api";
import { lineRects, rectToView } from "../geometry";
import { ask, edit, fail, goTo, openFile, set, tabOf, toast, undo, useStore } from "../store";
import type { Geom, PageView, Tab } from "../types";
import { Btn, size } from "../ui/bits";
import { Actions, type Body } from "../ui/Dialogs";
import { extraDialogs } from "../ui/extra";
import { WINDOWS } from "../platform";
import { menuExtras } from "./extras";
import { blocking, folderOf, save, stem, target, today } from "./save";

interface Signature { field: string; date: string | null; reason: string | null; signer: string | null; issuer: string | null; intact: boolean | null; wholeFile: boolean; trusted: boolean | null; note: string | null }
interface Report {
  encrypted: boolean; fonts: { name: string; kind: string; embedded: boolean; subset: boolean; pages: number[] }[]; files: { name: string; size: number | null; note: string }[];
  layers: string[]; scripts: number; launches: number; webLinks: number; missingObjects: number; brokenStreams: number; objects: number;
  access: { tagged: boolean; language: string | null; title: boolean; titleShown: boolean; headings: number; tables: number; figures: number; figuresWithoutText: number; contents: boolean };
  pdfa: { claims: string | null; problems: string[] };
}
const some = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const date = (s: string | null) => s?.replace(/^D:(\d{4})(\d\d)(\d\d)(\d\d)?(\d\d)?.*/, (_, y, m, d, h, i) => `${y}-${m}-${d}${h ? ` ${h}:${i ?? "00"}` : ""}`);

/** Runs a task over many pages; closing the dialog stops it. */
function useTask() {
  const [at, setAt] = useState<number | null>(null), id = useRef("");
  const stop = () => { if (id.current) void call("cancel", { ids: [id.current] }); };
  useEffect(() => stop, []);
  const run = async <T,>(cmd: string, args: Record<string, unknown>): Promise<T | null> => {
    const mine = (id.current = newId("k"));
    setAt(0);
    const on = channel<{ done: number; total: number }>((m) => id.current === mine && setAt(m.done / Math.max(1, m.total)));
    try {
      return await call<T>(cmd, { ...args, id: mine, on });
    } catch (e) {
      if (errorOf(e).code !== "cancelled") fail(e);
      return null;
    } finally {
      if (id.current === mine) (id.current = ""), setAt(null);
    }
  };
  return { at, run, stop };
}
const Bar = ({ at, text }: { at: number; text: string }) => <div role="status"><p className="muted">{text}</p><progress className="wide" value={at} max={1} aria-label={text} /></div>;

export function verdict(s: Signature): [string, string] {
  if (s.intact === false) return ["bad", "Not valid"];
  if (s.intact === null) return ["", "Could not be checked"];
  if (!s.wholeFile) return ["", "Signed part unchanged, file extended later"];
  return s.trusted ? ["good", "Valid, issuer known to Windows"] : ["", "Unchanged since signing, signer not confirmed"];
}
const Inspect: Body = ({ p, done }) => {
  const [x, setX] = useState<{ report: Report; signatures: Signature[]; fastView: boolean } | null>(null), [bad, setBad] = useState<[number, string][] | null>(null);
  const tab = useStore((s) => s.tabs.find((t) => t.id === p.doc)), task = useTask();
  useEffect(() => void call<typeof x>("inspect_document", { doc: p.doc }).then(setX).catch((e) => (fail(e), done(null))), []);
  if (!x) return <p role="status">Reading the document…</p>;
  const { report: r, signatures } = x, a = r.access, out = r.fonts.filter((f) => !f.embedded).length;
  const keep = async (i: number) => {
    const path = await pickSave({ title: "Save attached file", defaultPath: `${folderOf(tab!.path)}\\${r.files[i].name}` });
    if (path) await call("save_attachment", { doc: p.doc, index: i, path }).then(() => toast(`Saved ${path.split(/[\\/]/).pop()}`, false, { label: "Show in folder", run: () => void call("reveal", { path }).catch(fail) })).catch(fail);
  };
  return (
    <>
      <h2>What is in this document</h2>
      <p className="muted">{tab?.state.dirty ? "This describes the last saved version, without your newest edits." : "Everything is checked on this computer."}</p>
      <section><h3>Digital signatures</h3>
        {signatures.length ? signatures.map((s, i) => {
          const [c, t] = verdict(s);
          return <div key={i} className="sig"><b className={c}>{t}</b><span>{[s.signer && `Signer: ${s.signer}`, s.issuer && s.issuer !== s.signer && `issued by ${s.issuer}`, s.date && `stated time ${date(s.date)}`, s.reason && `reason: ${s.reason}`].filter(Boolean).join(", ")}</span>{s.note && <small className="muted">{s.note}</small>}</div>;
        }) : <p>None. A drawn or pasted signature is only a picture.</p>}
        {signatures.length > 0 && <small className="muted">Without internet access it is not known whether a certificate was withdrawn.</small>}
      </section>
      <section><h3>Attached files</h3>{r.files.length ? <ul className="plain">{r.files.map((f, i) => <li key={i} className="row"><span className="grow wrap">{f.name}{f.size !== null && <small className="muted"> {size(f.size)}</small>}{f.note && <small className="muted"> {f.note}</small>}</span><Btn small label="Save…" onClick={() => void keep(i)} /></li>)}</ul> : <p>None</p>}{r.files.length > 0 && <small className="muted">Attached files can be harmful. Open them only if you trust the sender.</small>}</section>
      <section><h3>Active content</h3><p>{[r.scripts && some(r.scripts, "script"), r.launches && some(r.launches, "command that starts a program", "commands that start programs"), r.webLinks && some(r.webLinks, "web link")].filter(Boolean).join(", ") || "None"}{(r.scripts > 0 || r.launches > 0) && ". OfflinePDF never runs them."}</p></section>
      <details><summary>Fonts: {r.fonts.length ? `${r.fonts.length}, ${out ? `${out} not embedded` : "all embedded"}` : "none"}</summary><table><tbody>{r.fonts.map((f, i) => <tr key={i}><td className="wrap">{f.name}</td><td>{f.kind}</td><td>{f.embedded ? (f.subset ? "Embedded in part" : "Embedded") : "Not embedded"}</td><td>{f.pages.length ? `Page ${f.pages[0]}${f.pages.length > 1 ? " and more" : ""}` : ""}</td></tr>)}</tbody></table></details>
      {r.layers.length > 0 && <details><summary>Layers: {r.layers.length}</summary><p className="wrap">{r.layers.join(", ")}</p></details>}
      <details><summary>Accessibility: {a.tagged ? "tagged for screen readers" : "not tagged for screen readers"}</summary>
        <ul>{[a.language ? `Language: ${a.language}` : "No language is set", a.title ? (a.titleShown ? "The title is shown in the window" : "Has a title, but asks to show the file name") : "No title", a.contents ? "Has a table of contents" : "No table of contents", a.tagged && `${some(a.headings, "heading")}, ${some(a.tables, "table")}, ${some(a.figures, "picture")}${a.figures ? `, ${a.figuresWithoutText} without a description` : ""}`].filter(Boolean).map((t) => <li key={String(t)}>{t}</li>)}</ul>
        <small className="muted">These are signs, not a full accessibility test. Reading order and quality of descriptions need a person.</small></details>
      <details><summary>Archiving (PDF/A): {r.pdfa.claims ? `states ${r.pdfa.claims}` : "not stated"}{r.pdfa.problems.length ? `, ${some(r.pdfa.problems.length, "basic rule")} not met` : ""}</summary>{r.pdfa.problems.length > 0 && <ul>{r.pdfa.problems.map((t) => <li key={t}>{t}</li>)}</ul>}<small className="muted">Only basic rules are checked. This does not prove that a file conforms.</small></details>
      <section><h3>Condition of the file</h3><p>{r.missingObjects || r.brokenStreams ? `${some(r.missingObjects, "missing part")}, ${some(r.brokenStreams, "damaged part")}` : "The structure is complete."}{x.fastView && " Arranged for fast web view."}{bad && (bad.length ? ` ${some(bad.length, "page")} cannot be shown: ${bad.slice(0, 20).map((b) => b[0]).join(", ")}.` : " Every page can be drawn.")}</p>
        {task.at !== null ? <Bar at={task.at} text="Drawing every page…" /> : !bad && <Btn small label="Check every page" onClick={async () => setBad(await task.run("check_pages", { doc: p.doc }))} />}</section>
      <Actions><button className="btn primary" onClick={() => done(null)}>Close</button></Actions>
    </>
  );
};

const RIGHTS: [number, string][] = [[4 | 2048, "Printing"], [16, "Copying text and pictures"], [8, "Changing the content"], [32, "Annotating"], [256, "Filling in forms"], [1024, "Rearranging pages"]];
/** Bits that are always set: reserved ones, and access for screen readers. */
const BASE = 0xfffff2c0;
const Protect: Body = ({ p, done }) => {
  const tab = tabOf(p.doc)!, [user, setUser] = useState(""), [again, setAgain] = useState(""), [owner, setOwner] = useState(""), [off, setOff] = useState<number[]>([]);
  const wrong = user !== again ? "The two passwords are different." : off.length && !owner ? "Limits need an owner password, or they could never be lifted." : off.length && owner === user ? "The owner password must differ from the one for opening." : !user && !owner ? "Enter a password." : "";
  const go = async (e: React.FormEvent) => {
    e.preventDefault();
    if (wrong) return;
    const permissions = RIGHTS.reduce((v, [b], i) => (off.includes(i) ? v : v | b), BASE) >>> 0;
    if (await save(p.doc, true, { protection: { user, owner: owner || null, permissions } })) done(true);
  };
  return (
    <form onSubmit={go}>
      <h2>Password and permissions</h2>
      {tab.encrypted && <p className="row"><span className="grow">This document is protected now.</span><Btn label="Save without protection…" onClick={async () => { if (await save(p.doc, true, { protection: { user: null, owner: null, permissions: 0 } })) done(true); }} /></p>}
      <div className="grid2">
        <label>Password for opening<input type="password" autoComplete="new-password" value={user} onChange={(e) => setUser(e.target.value)} /></label>
        <label>Repeat it<input type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} aria-invalid={user !== again} /></label>
        <label>Owner password (lifts all limits)<input type="password" autoComplete="new-password" value={owner} onChange={(e) => setOwner(e.target.value)} /></label>
      </div>
      <fieldset><legend>Allowed without the owner password</legend>{RIGHTS.map(([, t], i) => <label key={t} className="check"><input type="checkbox" checked={!off.includes(i)} onChange={() => setOff(off.includes(i) ? off.filter((x) => x !== i) : [...off, i])} /> {t}</label>)}</fieldset>
      <p className="muted">Encrypted with AES-256. A forgotten password cannot be recovered. Limits are a request that other programs may ignore; only the password for opening really protects the content.</p>
      <p className={user || owner || off.length ? "bad" : "muted"} role="status">{wrong}</p>
      <Actions><button type="button" className="btn" onClick={() => done(null)}>Cancel</button><button className="btn primary" disabled={!!wrong}>Save as…</button></Actions>
    </form>
  );
};

/** One page picture with marked areas. */
function Sheet({ doc, page, ranges, color, width = 380, label }: { doc: number; page: PageView; ranges?: [number, number][]; color?: string; width?: number; label: string }) {
  const c = useRef<HTMLCanvasElement>(null), [marks, setMarks] = useState<{ x: number; y: number; w: number; h: number }[]>([]);
  const k = Math.min(width / page.w, (width * 1.45) / page.h), w = Math.round(page.w * k), h = Math.round(page.h * k);
  useEffect(() => {
    const stop = new AbortController(), box = c.current?.parentElement;
    const load = () => fetchPage({ doc, uid: page.uid, w: w * 2, h: h * 2, prio: 2, signal: stop.signal }).then((p) => {
      if (!c.current) return;
      [c.current.width, c.current.height] = [p.bitmap.width, p.bitmap.height];
      c.current.getContext("bitmaprenderer")!.transferFromImageBitmap(p.bitmap);
    }).catch(() => undefined);
    const see = new IntersectionObserver((v) => v.some((x) => x.isIntersecting) && (see.disconnect(), void load()));
    if (box) see.observe(box);
    setMarks([]);
    if (ranges?.length) void Promise.all([call<{ geom: Geom }>("page_meta", { doc, uid: page.uid }), call<{ boxes: number[] }>("page_text", { doc, uid: page.uid })]).then(([m, t]) => !stop.signal.aborted && setMarks(ranges.flatMap(([a, b]) => lineRects(t.boxes, a, b)).map((q) => rectToView(m.geom, q)))).catch(fail);
    return () => (see.disconnect(), stop.abort());
  }, [doc, page.uid]);
  return <div className="pagepic" role="img" aria-label={label} style={{ width: w, height: h }}><canvas ref={c} />{marks.map((m, i) => <i key={i} style={{ left: m.x * k - 1, top: m.y * k - 1, width: m.w * k + 2, height: m.h * k + 2, background: color }} />)}</div>;
}

const Repeated: Body = ({ p, done }) => {
  // Pages as they were at the start: the list is still on screen for a moment after some were deleted.
  const [pages] = useState(() => tabOf(p.doc)!.state.pages), task = useTask(), [v, setV] = useState<number[][] | null>(null), [keep, setKeep] = useState<number[]>([]);
  useEffect(() => void task.run<number[][]>("repeated_pages", { doc: p.doc }).then((r) => (r ? setV(r) : done(null))), []);
  const extra = (v ?? []).flatMap((g) => g.slice(1)).filter((u) => !keep.includes(u)), no = (u: number) => pages.findIndex((x) => x.uid === u) + 1;
  return (
    <>
      <h2>Repeated pages</h2>
      {!v ? <Bar at={task.at ?? 0} text="Comparing all pages…" /> : !v.length ? <p>No page appears twice.</p> : <>
        <p className="muted">These pages look exactly the same and contain the same text. The first of each group always stays.</p>
        <div className="rows">{v.map((g) => <div key={g[0]} className="group">{g.map((u, i) => <label key={u} className="stack"><Sheet doc={p.doc} page={pages[no(u) - 1]} width={92} label={`Page ${no(u)}`} />{i ? <span className="check"><input type="checkbox" aria-label={`Delete page ${no(u)}`} checked={!keep.includes(u)} onChange={() => setKeep(keep.includes(u) ? keep.filter((x) => x !== u) : [...keep, u])} /> Page {no(u)}</span> : <span className="muted">Page {no(u)}, stays</span>}</label>)}</div>)}</div>
      </>}
      <Actions><button className="btn" onClick={() => done(null)}>{v?.length ? "Cancel" : v ? "Close" : "Stop"}</button>{!!v?.length && <button className="btn primary" disabled={!extra.length} onClick={async () => {
        if (await edit(p.doc, { op: "delete", pages: extra })) (toast(`Deleted ${some(extra.length, "repeated page")}`, false, { label: "Undo", run: () => void undo(p.doc) }), done(true));
      }}>Delete {some(extra.length, "page")}</button>}</Actions>
    </>
  );
};

const LEVELS: [string, number | null, number, string][] = [["Small", 110, 60, "for reading on a screen and sending"], ["Medium", 150, 75, "good on screens, fine for everyday printing"], ["Large", 220, 85, "for good prints"], ["Keep pictures as they are", null, 100, "only stores the file more tightly"]];
const Smaller: Body = ({ p, done }) => {
  const [at, setAt] = useState(1), [busy, setBusy] = useState(false), t = tabOf(p.doc)!;
  const go = async (e: React.FormEvent) => {
    e.preventDefault();
    const path = await target("Save a smaller copy", `${stem(t.path)} (smaller)`, folderOf(t.path));
    if (!path) return;
    setBusy(true);
    try {
      const r = await blocking("Making a smaller copy…", () => call<{ path: string; before: number; after: number; written: boolean }>("smaller_copy", { doc: p.doc, path, dpi: LEVELS[at][1], quality: LEVELS[at][2], date: today() }));
      if (!r.written) toast("This document is already stored tightly. No copy was made, because it would not have been smaller.");
      else {
        set((s) => ({ libraryRev: s.libraryRev + 1 }));
        toast(`${size(r.before)} became ${size(r.after)}`, false, { label: "Open", run: () => void openFile(r.path) });
      }
      done(true);
    } catch (x) {
      fail(x);
      setBusy(false);
    }
  };
  return (
    <form onSubmit={go}>
      <h2>Make a smaller copy</h2>
      <div className="stack">{LEVELS.map(([n, dpi, , why], i) => <label key={n} className="check"><input type="radio" name="level" checked={at === i} onChange={() => setAt(i)} /> <span>{n}{dpi && `, pictures up to ${dpi} dpi`}<small className="muted"> {why}</small></span></label>)}</div>
      <p className="muted">Your document stays as it is. Pictures lose some detail, and digital signatures are not kept in the copy.</p>
      <Actions><button type="button" className="btn" disabled={busy} onClick={() => done(null)}>Cancel</button><button className="btn primary" disabled={busy}>Save copy…</button></Actions>
    </form>
  );
};

const Fast: Body = ({ p, done }) => {
  const [busy, setBusy] = useState(false), t = tabOf(p.doc)!;
  const go = async (e: React.FormEvent) => {
    e.preventDefault();
    const path = await target("Save a fast web view copy", `${stem(t.path)} (web)`, folderOf(t.path));
    if (!path) return;
    setBusy(true);
    for (let dropSignatures = false; ; ) {
      try {
        const out = await blocking("Making a copy for the web…", () => call<string>("fast_copy", { doc: p.doc, path, date: today(), dropSignatures }));
        set((s) => ({ libraryRev: s.libraryRev + 1 }));
        toast("Saved a copy for fast web view", false, { label: "Open", run: () => void openFile(out) });
        return done(true);
      } catch (x) {
        if (errorOf(x).code === "signed" && !dropSignatures) {
          dropSignatures = !!(await ask("confirm", { title: "The copy will not be signed", yes: "Save without the signature", danger: true, body: "This document is digitally signed. Rearranging it for the web makes the signature invalid, so the copy keeps only its picture. The signed document stays as it is." }));
          if (dropSignatures) continue;
        } else fail(x);
        return setBusy(false);
      }
    }
  };
  return (
    <form onSubmit={go}>
      <h2>Copy for fast web view</h2>
      <p>A browser can show the first page of this copy while the rest is still loading. Use it for files you put on a website.</p>
      <p className="muted">Your document stays as it is. A password stays in place. On this computer the copy opens no faster than the original.</p>
      <Actions><button type="button" className="btn" disabled={busy} onClick={() => done(null)}>Cancel</button><button className="btn primary" disabled={busy}>Save copy…</button></Actions>
    </form>
  );
};

interface Difference { a: number | null; b: number | null; kind: "same" | "changed" | "added" | "removed"; gone: [number, number][]; new: [number, number][]; look: boolean }
const Compare: Body = ({ p, done }) => {
  const a = tabOf(p.doc)!, tabs = useStore((s) => s.tabs), [other, setOther] = useState<number | null>(null), [v, setV] = useState<Difference[] | null>(null), [at, setAt] = useState(0), task = useTask();
  const b = tabs.find((t) => t.id === other);
  const start = async (id: number) => {
    setOther(id);
    const r = await task.run<Difference[]>("compare_documents", { a: p.doc, b: id });
    if (r) setV(r.filter((x) => x.kind !== "same" || x.look)); else setOther(null);
  };
  const choose = async () => {
    const f = await pick({ title: "PDF to compare with", filters: [{ name: "PDF documents", extensions: ["pdf"] }] });
    if (typeof f !== "string") return;
    const id = await openFile(f, { background: true });
    if (id === p.doc) toast("That is the same file. Choose another one."); else if (id !== null) await start(id);
  };
  if (!b || !v) return (
    <>
      <h2>Show differences</h2>
      {b ? <Bar at={task.at ?? 0} text={`Comparing ${a.name} with ${b.name}…`} /> : <><p>Compare <b className="wrap">{a.name}</b> with:</p><div className="stack">{tabs.filter((t) => t.id !== p.doc).map((t) => <button key={t.id} className="btn" onClick={() => void start(t.id)}>{t.name}</button>)}<Btn className="primary" label="Choose a file…" onClick={() => void choose()} /></div></>}
      <Actions><button className="btn" onClick={() => (b ? task.stop() : done(null))}>{b ? "Stop" : "Cancel"}</button></Actions>
    </>
  );
  const x = v[at];
  const name = (d: Difference) => d.kind === "added" ? `Page ${d.b! + 1} is new` : d.kind === "removed" ? `Page ${d.a! + 1} is missing` : `Page ${d.a! + 1}${d.a !== d.b ? `, now ${d.b! + 1}` : ""}: ${d.kind === "changed" ? some(Math.max(d.gone.length, d.new.length), "text change") : "looks different"}`;
  const side = (t: Tab, i: number | null, r: [number, number][], color: string) => <div><p className="clip" title={t.path}>{t.name}</p>{i === null ? <p className="muted">Not in this document</p> : <><Sheet key={`${t.id}.${i}`} doc={t.id} page={t.state.pages[i]} ranges={r} color={color} label={`Page ${i + 1} of ${t.name}`} /><Btn small label={`Go to page ${i + 1}`} onClick={() => { set({ active: t.id }); goTo(t.id, i); done(null); }} /></>}</div>;
  return (
    <>
      <h2>{v.length ? some(v.length, "page with differences", "pages with differences") : "No differences"}</h2>
      {!v.length ? <p>All pages contain the same words and look the same.</p> : (
        <div className="diff"><div className="rows" role="listbox" aria-label="Differences">{v.map((d, i) => <button key={i} role="option" aria-selected={i === at} className={`item ${i === at ? "on" : ""}`} onClick={() => setAt(i)}>{name(d)}</button>)}</div>
          {side(a, x.a, x.gone, "rgb(210 40 30 / .28)")}{side(b, x.b, x.new, "rgb(20 150 60 / .28)")}</div>
      )}
      <p className="muted">Red marks words that are only in the first document, green those only in the second. Annotations that are not saved yet are left out.</p>
      <Actions><button className="btn primary" onClick={() => done(null)}>Close</button></Actions>
    </>
  );
};

Object.assign(extraDialogs, { inspect: Inspect, protect: Protect, repeated: Repeated, smaller: Smaller, fast: Fast, compare: Compare });
const before = menuExtras.items;
menuExtras.items = (t) => [...before(t),
  { label: "Show differences…", run: () => void ask("compare", { doc: t.id }) },
  { label: "Find repeated pages…", run: () => void ask("repeated", { doc: t.id }) },
  { label: "Make a smaller copy…", run: () => void ask("smaller", { doc: t.id }) },
  // Made by qpdf, which only comes with the Windows version.
  WINDOWS ? { label: "Copy for fast web view…", run: () => void ask("fast", { doc: t.id }) } : null,
  { label: "Password and permissions…", run: () => void ask("protect", { doc: t.id }) },
  { label: "Signatures and contents…", run: () => void ask("inspect", { doc: t.id }) },
];
