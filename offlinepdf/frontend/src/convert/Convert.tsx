import { useEffect, useRef, useState } from "react";
import { FilePlus2, FolderOpen, X } from "lucide-react";
import { pick } from "../files";
import { call } from "../api";
import { openers } from "../commands";
import { features } from "../features";
import { settingsExtras } from "../home/extras";
import { PHONE } from "../platform";
import { menuExtras } from "../reader/extras";
import { hooks, fail, openFile, saveUi, set, setUi, toast, useStore } from "../store";
import { Btn, size, when } from "../ui/bits";
import { addFiles, canCombine, cancel, clearDone, isBusy, language, loadInfo, now, put, retry, start, targetsOf, useQueue, usesOcr, type Format, type Job, type Options } from "./queue";

const NAMES: Record<string, string> = { docx: "Word", doc: "Word 97–2003", odt: "OpenDocument text", rtf: "Rich text", xlsx: "Excel", xls: "Excel 97–2003", ods: "OpenDocument sheet", csv: "CSV table", pptx: "PowerPoint", ppt: "PowerPoint 97–2003", odp: "OpenDocument slides", txt: "Plain text", md: "Markdown", html: "Web page", epub: "E-book" };
const label = (e: string) => (NAMES[e] ? `${NAMES[e]} (${e.toUpperCase()})` : e.toUpperCase());
const toLabel = (kind: string, e: string) => (kind === "pdf" && e === "pdf" ? "Searchable PDF" : label(e));
const PICTURES = ["jpg", "png", "webp", "tiff", "bmp"];

async function choose() {
  const all = now().info?.formats.map((f) => f.kind) ?? [];
  const r = await pick({ multiple: true, title: "Add files to convert", filters: [{ name: "Supported files", extensions: [...all, "jpeg", "tif", "htm", "markdown", "xlsm", "tsv", "log"] }, { name: "All files", extensions: ["*"] }] });
  if (r) await addFiles(Array.isArray(r) ? r : [r]);
}

function Convert() {
  const q = useQueue(), { sources, jobs, options: o, info } = q;
  const drop = useRef<HTMLDivElement>(null);
  useEffect(() => {
    void loadInfo();
    const el = drop.current!, take = (e: Event) => void addFiles((e as CustomEvent<string[]>).detail);
    el.addEventListener("files", take);
    return () => el.removeEventListener("files", take);
  }, []);
  const good = sources.filter((s) => !s.error), ready = good.filter((s) => !s.locked || s.password);
  const kinds = [...new Set(good.map((s) => s.kind))];
  const catOf = (k: string) => info?.formats.find((f) => f.kind === k)?.category;
  const any = (f: (kind: string, to: string, how: string) => boolean) => good.some((s) => f(s.kind, s.to, targetsOf(s.kind).find((t) => t.ext === s.to)?.how ?? ""));
  const toPic = any((_, to) => PICTURES.includes(to)), browser = any((_, __, how) => how === "browser"), picPdf = any((k, to) => catOf(k) === "image" && to === "pdf");
  const setO = (p: Partial<Options>) => put({ options: { ...o, ...p } });
  const num = (k: "quality" | "dpi" | "maxSide" | "margin", text: string, min: number, max: number, hint?: string) => (
    <label className="setting"><span>{text}{hint && <small className="muted">{hint}</small>}</span><input type="number" min={min} max={max} value={o[k]} onChange={(e) => setO({ [k]: Math.min(max, Math.max(0, Math.round(+e.target.value) || 0)) } as Partial<Options>)} /></label>
  );
  const join = canCombine(good);
  // Where recognition is a choice; for a searchable PDF and for text from pictures it is the whole point.
  const mayOcr = any((k, to) => (k === "pdf" && ["txt", "html", "docx", "xlsx"].includes(to)) || (catOf(k) === "image" && k !== "svg" && to === "pdf"));
  const ocr = good.some(usesOcr) || (mayOcr && o.ocr), chosen = useStore((s) => s.ui.ocrLanguage), langs = info?.languages ?? [];
  return (
    <div className="screen convert" ref={drop} data-drop>
      <h1>Conversion Studio</h1>
      <div className="dropzone">
        <Btn className="primary" icon={<FilePlus2 size={16} />} label="Add files" onClick={choose} />
        <span className="muted">{q.reading ? "Reading the files…" : "or drop them here. The originals are never changed."}</span>
      </div>
      {sources.length > 0 && <>
        {kinds.length > 0 && good.length > 1 && <div className="row bulk">{kinds.map((k) => (
          <label key={k}>All {k.toUpperCase()} to <select aria-label={`All ${k.toUpperCase()} files to`} value={good.filter((s) => s.kind === k).every((s, _, v) => s.to === v[0].to) ? good.find((s) => s.kind === k)!.to : ""} onChange={(e) => put({ sources: sources.map((s) => (s.kind === k ? { ...s, to: e.target.value } : s)) })}>
            <option value="" disabled>different</option>{targetsOf(k).map((t) => <option key={t.ext} value={t.ext}>{toLabel(k, t.ext)}</option>)}</select></label>))}</div>}
        <ul className="plain files">{sources.map((s) => {
          const ts = targetsOf(s.kind), t = ts.find((x) => x.ext === s.to), up = (p: Partial<typeof s>) => put({ sources: now().sources.map((x) => (x.path === s.path ? { ...x, ...p } : x)) });
          return (
            <li key={s.path}>
              <span className="chip">{s.kind === "unknown" ? "?" : s.kind.toUpperCase()}</span>
              <span className="grow"><b className="clip" title={s.path}>{s.name}</b><small className={s.error ? "bad" : "muted"}>{s.error ?? [size(s.size), s.pages && `${s.pages} ${s.pages === 1 ? "page" : "pages"}`, t?.note].filter(Boolean).join(" · ")}</small></span>
              {s.locked && !s.error && <input type="password" placeholder="Password" aria-label={`Password for ${s.name}`} value={s.password} onChange={(e) => up({ password: e.target.value })} />}
              {!s.error && <select aria-label={`Convert ${s.name} to`} value={s.to} onChange={(e) => up({ to: e.target.value })}>{ts.map((x) => <option key={x.ext} value={x.ext}>{toLabel(s.kind, x.ext)}</option>)}</select>}
              <Btn small icon={<X size={15} />} tip={`Remove ${s.name} from the list`} onClick={() => put({ sources: now().sources.filter((x) => x.path !== s.path) })} />
            </li>
          );
        })}</ul>
        {good.length > 0 && <section className="options">
          {mayOcr && <label className="setting"><span>Recognize text in scans (OCR)<small className="muted">For scanned pages and pictures, which contain no text yet</small></span><input type="checkbox" checked={o.ocr} onChange={(e) => setO({ ocr: e.target.checked })} /></label>}
          {ocr && <label className="setting"><span>Language of the text<small className="muted">{langs.length ? "More languages: see Settings" : "No text recognition was found. See Settings"}</small></span><select value={chosen && langs.some((l) => l.id === chosen) ? chosen : language()} onChange={(e) => setUi({ ocrLanguage: e.target.value })}>{langs.map((l) => <option key={l.id} value={l.id}>{l.name}{l.engine === "tesseract" ? " (Tesseract)" : ""}</option>)}</select></label>}
          {ocr && good.some((s) => s.kind === "pdf") && <label className="setting"><span>Also read pages that contain some text<small className="muted">For pages that mix text and scanned pictures</small></span><input type="checkbox" checked={o.ocrAll} onChange={(e) => setO({ ocrAll: e.target.checked })} /></label>}
          {any((k) => k === "pdf") && <label className="setting"><span>Pages of PDF files<small className="muted">Empty means all, or for example 1-3, 7</small></span><input type="text" value={o.pages} onChange={(e) => setO({ pages: e.target.value })} /></label>}
          {any((k, to) => (k === "pdf" || k === "svg" || catOf(k) === "slides") && PICTURES.includes(to) || (k === "pdf" && to === "html" && o.look)) && num("dpi", "Resolution", 18, 1200, "Dots per inch: 96 for screens, 300 for printing")}
          {(any((_, to) => ["jpg", "webp"].includes(to)) || picPdf || any((k, to) => k === "pdf" && to === "html" && o.look)) && num("quality", "Picture quality", 1, 100, "1 to 100. Lower makes smaller files")}
          {(toPic || picPdf) && num("maxSide", "Longest side in pixels", 0, 16000, "0 keeps the size")}
          {(toPic || picPdf) && <label className="setting"><span>Shades of gray</span><input type="checkbox" checked={o.gray} onChange={(e) => setO({ gray: e.target.checked })} /></label>}
          {(browser || picPdf) && <label className="setting"><span>Paper</span><select value={o.paper} onChange={(e) => setO({ paper: e.target.value })}><option value="auto">{picPdf && !browser ? "As large as the picture" : "Automatic"}</option><option value="a4">A4</option><option value="letter">Letter</option></select></label>}
          {browser && <label className="setting"><span>Landscape</span><input type="checkbox" checked={o.landscape} onChange={(e) => setO({ landscape: e.target.checked })} /></label>}
          {browser && num("margin", "Margin in millimeters", 0, 60)}
          {any((k, to) => k === "pdf" && to === "html") && <label className="setting"><span>Web page from PDF</span><select value={o.look ? "look" : "flow"} onChange={(e) => setO({ look: e.target.value === "look" })}><option value="look">Keep the look of every page</option><option value="flow">Flowing text only</option></select></label>}
          {join && <label className="setting"><span>Join all pictures into one PDF</span><input type="checkbox" checked={q.combine} onChange={(e) => put({ combine: e.target.checked })} /></label>}
          <div className="setting"><span>Save in<small className="muted clip" title={q.folder ?? ""}>{q.folder ?? "The folder of each original file"}</small></span><span className="row">
            {q.folder && <button className="textbtn" onClick={() => put({ folder: null })}>Use original folders</button>}
            <Btn small icon={<FolderOpen size={15} />} label="Choose folder" onClick={async () => { const f = await pick({ directory: true, title: "Folder for converted files" }); if (typeof f === "string") put({ folder: f }); }} /></span></div>
        </section>}
        <div className="row"><Btn className="primary" label={join && q.combine ? "Create one PDF" : `Convert ${good.length} ${good.length === 1 ? "file" : "files"}`} disabled={!good.length || ready.length < good.length || (ocr && !langs.length)} onClick={start} /><Btn label="Clear list" onClick={() => put({ sources: [] })} />{ready.length < good.length && <span className="muted">Enter the password of each protected PDF first.</span>}</div>
      </>}
      {jobs.length > 0 && <section aria-live="polite"><h2>Queue
        {jobs.filter((j) => ["waiting", "running"].includes(j.status)).length > 1 && <button className="textbtn" onClick={() => cancel(jobs.map((j) => j.id))}>Stop all</button>}
        {jobs.some((j) => !["waiting", "running"].includes(j.status)) && <button className="textbtn" onClick={clearDone}>Clear finished</button>}</h2>
        <ul className="plain files jobs">{[...jobs].reverse().map((j) => <JobRow key={j.id} j={j} />)}</ul></section>}
      <History />
      {info && <details className="formats"><summary>Supported formats</summary><Formats formats={info.formats} /><p className="muted">{info.office ? `LibreOffice was found (${info.office}). It converts Office documents with their layout. It runs with macros switched off.` : "Word, Excel, PowerPoint and OpenDocument files are converted with their full layout if LibreOffice is installed. It is free, and can be set up in Settings."}</p></details>}
    </div>
  );
}
function Formats({ formats }: { formats: Format[] }) {
  return <table><thead><tr><th>From</th><th>To</th></tr></thead><tbody>{formats.map((f) => <tr key={f.kind}><td>{label(f.kind)}</td><td>{f.targets.map((t) => t.ext.toUpperCase()).join(", ") || <span className="muted">Needs LibreOffice</span>}</td></tr>)}</tbody></table>;
}
function JobRow({ j }: { j: Job }) {
  const [pw, setPw] = useState("");
  const live = j.status === "waiting" || j.status === "running";
  const text = j.status === "waiting" ? "Waiting" : j.status === "running" ? (j.total > 1 ? `${j.done} of ${j.total}` : "Working…") : j.status === "cancelled" ? "Stopped. Nothing was written." : j.status === "failed" ? j.message : `Done in ${(j.ms / 1000).toFixed(1)} s${j.outputs.length > 1 ? `, ${j.outputs.length} files` : ""}`;
  const pdf = j.outputs.length === 1 && /\.pdf$/i.test(j.outputs[0]);
  return (
    <li data-status={j.status}>
      <span className="chip">{j.target.toUpperCase()}</span>
      <span className="grow"><b className="clip" title={j.sources.join("\n")}>{j.status === "done" && j.outputs.length === 1 ? j.outputs[0].split(/[\\/]/).pop() : j.name}</b><small className={j.status === "failed" ? "bad" : "muted"}>{text}</small>
        {j.status === "running" && <progress aria-label={`Progress of ${j.name}`} max={j.total > 1 ? j.total : undefined} value={j.total > 1 ? j.done : undefined} />}</span>
      {live && <Btn small label="Stop" onClick={() => cancel([j.id])} />}
      {j.code === "password" && <input type="password" placeholder="Password" aria-label={`Password for ${j.name}`} value={pw} onChange={(e) => setPw(e.target.value)} />}
      {(j.status === "failed" || j.status === "cancelled") && <Btn small label="Try again" disabled={j.code === "password" && !pw} onClick={() => retry(j.id, pw)} />}
      {pdf && <Btn small label="Open" onClick={() => openFile(j.outputs[0])} />}
      {j.outputs.length > 0 && <Btn small label="Show in folder" onClick={() => call("reveal", { path: j.outputs[0] }).catch(fail)} />}
    </li>
  );
}
interface Past { id: number; source: string; target: string; outputs: string[]; status: string; message: string | null; started: number }
function History() {
  const rev = useStore((s) => s.libraryRev);
  const [rows, setRows] = useState<Past[]>([]), [all, setAll] = useState(false);
  const load = () => void call<Past[]>("conversion_history", { limit: 200 }).then(setRows).catch(fail);
  useEffect(load, [rev]);
  if (!rows.length) return null;
  return (
    <section><h2>History <button className="textbtn" onClick={() => call("clear_conversion_history").then(() => { load(); toast("History cleared. The converted files stay where they are."); }).catch(fail)}>Clear history</button></h2>
      <ul className="plain">{rows.slice(0, all ? 200 : 6).map((r) => <li key={r.id}>{r.source.split(/[\\/]/).pop()} to {r.target.toUpperCase()}: {r.status === "done" ? "done" : r.status === "failed" ? `failed. ${r.message?.replace(/\.$/, "")}` : "stopped"}, {when(r.started)}{r.outputs[0] && <button className="textbtn" onClick={() => call("reveal", { path: r.outputs[0] }).catch(fail)}>Show in folder</button>}</li>)}</ul>
      {rows.length > 6 && <button className="textbtn" onClick={() => setAll(!all)}>{all ? "Show fewer" : `Show all ${rows.length}`}</button>}</section>
  );
}
function OfficeSettings() {
  const info = useQueue().info, own = useStore((s) => s.ui.officeFolder), ownT = useStore((s) => s.ui.tesseractFolder), langs = info?.languages ?? [];
  useEffect(() => void loadInfo(), []);
  if (!info) return null;
  return (
    <section><h2>Conversion</h2>
      <div className="setting"><span>LibreOffice<small className="muted wrap">{info.office ? `Found: ${info.office}` : "Not found. With it, Word, Excel, PowerPoint and OpenDocument files keep their layout when they become PDFs. Install it from libreoffice.org, or choose the folder where it is."}</small></span><span className="row">
        {own && <button className="textbtn" onClick={async () => { setUi({ officeFolder: "" }); await saveUi().catch(fail); void loadInfo(); }}>Look in the usual place</button>}
        <Btn small label="Choose folder" onClick={async () => {
          const f = await pick({ directory: true, title: "LibreOffice folder" });
          if (typeof f !== "string") return;
          try { setUi({ officeFolder: await call<string>("check_office", { folder: f }) }); await saveUi(); await loadInfo(); } catch (e) { fail(e); }
        }} /></span></div>
      <div className="setting"><span>Text recognition (OCR)<small className="muted wrap">{langs.length ? `Ready: ${langs.map((l) => `${l.name}${l.bytes ? ` (Tesseract, ${size(l.bytes)})` : ""}`).join(", ")}.` : "No language is ready."} Windows brings its own recognition: add languages in Windows Settings, Time & language, Language & region. For others, such as Tamil, install Tesseract and its language files, or choose its folder.</small></span><span className="row">
        {ownT && <button className="textbtn" onClick={async () => { setUi({ tesseractFolder: "" }); await saveUi().catch(fail); void loadInfo(); }}>Look in the usual place</button>}
        <Btn small label="Choose Tesseract folder" onClick={async () => {
          const f = await pick({ directory: true, title: "Tesseract folder" });
          if (typeof f !== "string") return;
          try { setUi({ tesseractFolder: await call<string>("check_tesseract", { folder: f }) }); await saveUi(); await loadInfo(); } catch (e) { fail(e); }
        }} /></span></div>
    </section>
  );
}

export const convertFiles = (paths: string[], prefer?: string) => (set({ screen: "convert", active: null }), addFiles(paths, prefer));
const before = menuExtras.items;
const saved = (t: { state: { dirty: boolean } }) => t.state.dirty && toast("The last saved version is used. Save first to include your newest edits.");
// The phone version has no conversions yet, so nothing there points to them.
if (!PHONE) {
  features.Convert = Convert;
  settingsExtras.push(OfficeSettings);
  openers.other = (p) => void convertFiles(p);
  hooks.busy = isBusy;
  menuExtras.items = (t) => [...before(t), { label: "Recognize text (OCR)…", run: () => { saved(t); void convertFiles([t.path], "pdf"); } }, { label: "Convert to another format…", run: () => { saved(t); void convertFiles([t.path]); } }];
}
