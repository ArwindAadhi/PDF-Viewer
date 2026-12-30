import { pick, pickSave } from "../files";
import { ArrowDown, ArrowUp, FilePlus2, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { call, channel, errorOf, newId } from "../api";
import { applyState, ask, edit, fail, get, hooks, openFile, patchTab, saveTabs, set, settle, tabOf, toast, undo, useStore } from "../store";
import type { OutlineNode, Saved, Tab } from "../types";
import { Btn } from "../ui/bits";
import { Actions } from "../ui/Dialogs";
import { extraDialogs } from "../ui/extra";
import { PHONE } from "../platform";
import { menuExtras } from "./extras";
import { menuPages, parsePages } from "./PageTools";

const PDF = [{ name: "PDF documents", extensions: ["pdf"] }];
export const stem = (p: string) => p.split(/[\\/]/).pop()!.replace(/\.pdf$/i, "");
export const folderOf = (p: string) => p.replace(/[\\/][^\\/]*$/, "");
export const today = () => new Date().toLocaleDateString();

/** Runs work that must not be interrupted by further edits. */
export async function blocking<T>(text: string, f: () => Promise<T>): Promise<T> {
  set({ blocking: text });
  try {
    await settle();
    return await f();
  } finally {
    set({ blocking: null });
  }
}
/** The Windows dialog itself asks before an existing file is chosen, so its answer allows replacing. */
export const target = async (title: string, name: string, folder: string) => {
  const p = await pickSave({ title, defaultPath: `${folder}\\${name}.pdf`, filters: PDF });
  return p && !/\.pdf$/i.test(p) ? `${p}.pdf` : p;
};

/** Tabs whose own file may be replaced without asking again. */
const mayReplace = new Set<number>();
export interface SaveExtra { protection?: { user: string | null; owner: string | null; permissions: number }; flatten?: boolean }

export async function save(id: number, as = false, extra: SaveExtra = {}): Promise<boolean> {
  await settle();
  const t = tabOf(id);
  if (!t || get().blocking) return false;
  const special = !!extra.protection || !!extra.flatten;
  if (!as && !special && !t.state.dirty) return toast("There are no changes to save"), true;
  if (!as && t.disk === "missing") as = true;
  if (!as && !mayReplace.has(id)) {
    const a = await ask<"replace" | "copy">("saveway", { name: t.name });
    if (!a) return false;
    if (a === "replace") mayReplace.add(id);
    as = a === "copy";
  }
  let path: string | null = null;
  if (as) {
    path = await target("Save as", `${stem(t.path)}${t.disk === "missing" ? "" : " (edited)"}`, folderOf(t.path));
    if (!path) return false;
  }
  for (let dropSignatures = false, overNewer = false; ; ) {
    try {
      const r = await blocking("Saving…", () => call<Saved>("save_document", { doc: id, options: { path, replace: as, dropSignatures, overNewer, date: today(), ...extra } }));
      mayReplace.add(id);
      patchTab(id, { path: r.row.path, name: r.row.name, db: r.row.id, encrypted: r.encrypted, disk: "ok", recovery: false, sel: null });
      set((s) => ({ selected: null, libraryRev: s.libraryRev + 1 }));
      applyState(r.state);
      saveTabs();
      toast(`Saved ${r.row.name}`);
      return true;
    } catch (e) {
      if (errorOf(e).code === "signed" && !dropSignatures) {
        dropSignatures = !!(await ask("confirm", {
          title: "Saving removes the digital signature", yes: "Save without the signature", danger: true,
          body: "This document is digitally signed. A changed file can no longer carry that signature, so only its picture will remain. The signed original is kept if you save a copy.",
        }));
        if (dropSignatures) continue;
        return false;
      }
      if (errorOf(e).code === "newer" && !overNewer) {
        overNewer = await ask<boolean>("confirm", { title: "Replace the newer file?", yes: "Replace it", danger: true, body: `${t.name} was changed by another program after you opened it. Saving now would undo those changes. Cancel and use "Save as" to keep both.` }) === true;
        if (overNewer) continue;
        return false;
      }
      // The document stays open with every edit, whatever went wrong.
      const x = errorOf(e);
      toast(`Not saved. ${x.message}`, true, x.code === "changed" ? undefined : { label: "Save a copy", run: () => void save(id, true, extra) });
      return false;
    }
  }
}
hooks.save = (id, as) => save(id, as);

async function extract(t: Tab, uids: number[]) {
  const order = t.state.pages.map((p) => p.uid).filter((u) => uids.includes(u));
  const n = t.state.pages.findIndex((p) => p.uid === order[0]) + 1;
  const path = await target("Extract pages to a new PDF", `${stem(t.path)} - ${order.length === 1 ? `page ${n}` : `${order.length} pages`}`, folderOf(t.path));
  if (!path) return;
  try {
    const out = await blocking("Extracting pages…", () => call<string>("export_pages", { doc: t.id, pages: order, path, replace: true, date: today() }));
    set((s) => ({ libraryRev: s.libraryRev + 1 }));
    toast(`Extracted ${order.length} ${order.length === 1 ? "page" : "pages"}`, false, { label: "Open", run: () => void openFile(out) });
  } catch (e) {
    fail(e);
  }
}

interface Part { name: string; pages: number[] }
/** Parts of a document for each way of splitting it, or a message saying what is wrong. */
export function parts(t: Tab, way: string, every: string, ranges: string, outline: OutlineNode[]): Part[] | string {
  const base = stem(t.path), uids = t.state.pages.map((p) => p.uid), n = uids.length;
  const label = (a: number, b: number) => `${base} - ${a === b ? `page ${a}` : `pages ${a}-${b}`}`;
  if (way === "every") {
    const k = +every;
    if (!Number.isInteger(k) || k < 1) return "Enter how many pages each file should have.";
    if (k >= n) return `This document has only ${n} ${n === 1 ? "page" : "pages"}.`;
    return Array.from({ length: Math.ceil(n / k) }, (_, i) => ({ name: label(i * k + 1, Math.min(n, (i + 1) * k)), pages: uids.slice(i * k, (i + 1) * k) }));
  }
  if (way === "ranges") {
    const out: Part[] = [];
    for (const r of ranges.split(",").map((x) => x.trim()).filter(Boolean)) {
      const p = parsePages(r, t);
      if (!p) return `"${r}" is not a range of pages in this document.`;
      out.push({ name: label(uids.indexOf(p[0]) + 1, uids.indexOf(p[p.length - 1]) + 1), pages: p });
    }
    return out.length ? out : "Enter the pages of each file, separated by commas.";
  }
  const starts: [number, string][] = [];
  for (const o of outline) {
    const at = o.page === null ? -1 : uids.indexOf(o.page);
    if (at >= 0 && !starts.some((s) => s[0] === at)) starts.push([at, o.title]);
  }
  starts.sort((a, b) => a[0] - b[0]);
  if (!starts.length) return "This document has no contents entries that lead to a page.";
  if (starts[0][0] > 0) starts.unshift([0, "Beginning"]);
  return starts.map(([at, title], i) => ({ name: `${String(i + 1).padStart(2, "0")} ${title.slice(0, 80)}`, pages: uids.slice(at, starts[i + 1]?.[0] ?? n) }));
}

function SplitDialog({ p, done }: { p: { doc: number }; done: (v: unknown) => void }) {
  const t = useStore((s) => s.tabs.find((x) => x.id === p.doc))!;
  const [way, setWay] = useState("every"), [every, setEvery] = useState("1"), [ranges, setRanges] = useState("");
  const [outline, setOutline] = useState<OutlineNode[]>(t.state.outline ?? []);
  const [run, setRun] = useState<{ id: string; text: string } | null>(null);
  useEffect(() => void (t.state.outline ?? call<OutlineNode[]>("outline", { doc: p.doc }).then(setOutline).catch(() => undefined)), []);
  const list = parts(t, way, every, ranges, outline);
  const go = async (e: React.FormEvent) => {
    e.preventDefault();
    if (typeof list === "string" || run) return;
    const folder = await pick({ directory: true, title: "Folder for the new files", defaultPath: folderOf(t.path) });
    if (typeof folder !== "string") return;
    const id = newId("p");
    setRun({ id, text: "Starting…" });
    const on = channel<{ done: number; total: number; name: string }>((m) => setRun({ id, text: `File ${m.done + 1} of ${m.total}: ${m.name}` }));
    try {
      const out = await call<string[]>("split_document", { doc: t.id, parts: list, folder, date: today(), id, on });
      set((s) => ({ libraryRev: s.libraryRev + 1 }));
      toast(out.length < list.length ? `Stopped after ${out.length} of ${list.length} files` : `Made ${out.length} files`, false, out[0] && !PHONE ? { label: "Show in folder", run: () => void call("reveal", { path: out[0] }).catch(fail) } : undefined);
      done(true);
    } catch (x) {
      fail(x);
      setRun(null);
    }
  };
  return (
    <form onSubmit={go}>
      <h2>Split document</h2>
      <div className="stack">
        <label className="check"><input type="radio" name="way" checked={way === "every"} onChange={() => setWay("every")} /> A new file after every <input type="text" aria-label="Pages per file" inputMode="numeric" size={4} value={every} onChange={(e) => (setWay("every"), setEvery(e.target.value))} /> pages</label>
        <label className="check"><input type="radio" name="way" checked={way === "ranges"} onChange={() => setWay("ranges")} /> One file per range</label>
        {way === "ranges" && <input type="text" aria-label="Page ranges" placeholder="1-3, 4-8, 9" value={ranges} onChange={(e) => setRanges(e.target.value)} autoFocus />}
        {outline.length > 0 && <label className="check"><input type="radio" name="way" checked={way === "contents"} onChange={() => setWay("contents")} /> One file per chapter in the contents</label>}
      </div>
      <p className="muted" role="status">{run ? run.text : typeof list === "string" ? list : `${list.length} ${list.length === 1 ? "file" : "files"}. Existing files are never replaced.`}</p>
      <Actions><button type="button" className="btn" onClick={() => (run ? void call("cancel", { ids: [run.id] }) : done(null))}>{run ? "Stop" : "Cancel"}</button><button className="btn primary" disabled={typeof list === "string" || !!run}>{PHONE ? "Split" : "Choose folder and split"}</button></Actions>
    </form>
  );
}

interface MergeFile { key: string; path: string; name: string; pages: number; password: string | null; range: string }
function MergeDialog({ p, done }: { p: { paths: string[] }; done: (v: unknown) => void }) {
  const [files, setFiles] = useState<MergeFile[]>([]), [contents, setContents] = useState(true), [busy, setBusy] = useState(false);
  const add = async (paths: string[]) => {
    for (const path of paths) {
      let password: string | null = null;
      for (;;) {
        try {
          const r: { pages: number; name: string } = await call("probe_pdf", { path, password });
          const f = { key: newId("m"), path, name: r.name, pages: r.pages, password, range: "" };
          setFiles((x) => [...x, f]);
        } catch (e) {
          if (errorOf(e).code !== "password") fail(e);
          else {
            const next: string | null = await ask<string>("password", { name: path.split(/[\\/]/).pop(), wrong: password !== null });
            if (next !== null) {
              password = next;
              continue;
            }
          }
        }
        break;
      }
    }
  };
  useEffect(() => void add(p.paths), []);
  const choose = async () => {
    const r = await pick({ multiple: true, title: "Add PDFs to merge", filters: PDF });
    if (r) await add(Array.isArray(r) ? r : [r]);
  };
  const move = (i: number, by: number) => setFiles((x) => {
    const n = [...x];
    [n[i], n[i + by]] = [n[i + by], n[i]];
    return n;
  });
  const go = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!files.length || busy) return;
    const path = await target("Save merged PDF", "Merged", folderOf(files[0].path));
    if (!path) return;
    setBusy(true);
    try {
      const out = await call<string>("merge_files", { items: files.map(({ path, password, range }) => ({ path, password, range })), path, replace: true, contents });
      set((s) => ({ libraryRev: s.libraryRev + 1 }));
      done(true);
      await openFile(out);
    } catch (x) {
      fail(x);
      setBusy(false);
    }
  };
  return (
    <form onSubmit={go}>
      <h2>Merge PDFs</h2>
      <ol className="mergelist">
        {files.map((f, i) => (
          <li key={f.key}>
            <span className="clip" title={f.path}>{f.name}</span><span className="muted">{f.pages} {f.pages === 1 ? "page" : "pages"}</span>
            <input type="text" aria-label={`Pages of ${f.name}`} placeholder="All pages" size={12} value={f.range} onChange={(e) => setFiles((x) => x.map((y) => (y.key === f.key ? { ...y, range: e.target.value } : y)))} />
            <Btn small icon={<ArrowUp size={14} />} tip={`Move ${f.name} up`} disabled={!i} onClick={() => move(i, -1)} />
            <Btn small icon={<ArrowDown size={14} />} tip={`Move ${f.name} down`} disabled={i === files.length - 1} onClick={() => move(i, 1)} />
            <Btn small icon={<Trash2 size={14} />} tip={`Leave out ${f.name}`} onClick={() => setFiles((x) => x.filter((y) => y.key !== f.key))} />
          </li>
        ))}
      </ol>
      {!files.length && <p className="muted">Add the files to join, in the order they should appear.</p>}
      <Btn icon={<FilePlus2 size={16} />} label="Add files…" onClick={choose} disabled={busy} />
      <p><label className="check"><input type="checkbox" checked={contents} onChange={(e) => setContents(e.target.checked)} /> Add an entry for each file to the contents</label></p>
      <p className="muted">{busy ? "Merging…" : "The original files stay as they are. Edits that are not saved yet are not included."}</p>
      <Actions><button type="button" className="btn" disabled={busy} onClick={() => done(null)}>Cancel</button><button className="btn primary" disabled={!files.length || busy}>Merge</button></Actions>
    </form>
  );
}
export const merge = (paths: string[] = []) => ask("merge", { paths });

extraDialogs.saveway = PHONE ? ({ p, done }) => (
  <>
    <h2>Save changes to {p.name}?</h2>
    <p>They are saved in OfflinePDF. The file you opened from the phone stays as it was. Use "Save to phone" or "Share" to pass the result on.</p>
    <Actions><button className="btn" onClick={() => done(null)}>Cancel</button><button className="btn" onClick={() => done("copy")}>Save as new…</button><button className="btn primary" data-focus onClick={() => done("replace")}>Save</button></Actions>
  </>
) : ({ p, done }) => (
  <>
    <h2>Save changes to {p.name}?</h2>
    <p>You can replace the original file, or keep it and save a copy with your changes.</p>
    <Actions><button className="btn" onClick={() => done(null)}>Cancel</button><button className="btn" onClick={() => done("replace")}>Replace the original</button><button className="btn primary" data-focus onClick={() => done("copy")}>Save a copy…</button></Actions>
  </>
);
extraDialogs.split = SplitDialog;
extraDialogs.merge = MergeDialog;
menuPages.extract = (t, u) => void extract(t, u);
menuPages.split = (t) => void ask("split", { doc: t.id });
menuExtras.canSave = true;
menuExtras.items = (t) => [
  { label: "Save", keys: "Ctrl+S", run: () => void save(t.id) },
  { label: "Save as…", keys: "Ctrl+Shift+S", run: () => void save(t.id, true) },
  t.form === 1 || t.form === 3 ? { label: "Clear form fields", run: async () => {
    const names = await call<string[]>("form_names", { doc: t.id }).catch((e) => (fail(e), null));
    if (names && !names.length) toast("This form has no fields that can be changed");
    else if (names && (await edit(t.id, { op: "clearForm", names }))) toast("Form cleared", false, { label: "Undo", run: () => void undo(t.id) });
  } } : null,
  { label: "Merge with other PDFs…", run: () => void merge([t.path]) },
];
