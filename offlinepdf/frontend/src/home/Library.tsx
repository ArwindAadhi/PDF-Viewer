import { useEffect, useMemo, useRef, useState } from "react";
import { pick } from "../files";
import { ArrowDownUp, ChevronDown, Copy, FileImage, FileSpreadsheet, FileText, FolderPlus, LayoutGrid, List, MoreHorizontal, Pencil, Pin, Plus, Presentation, Search, Star, Trash2 } from "lucide-react";
import { call, channel, newId, ORIGIN } from "../api";
import { openers } from "../commands";
import { features } from "../features";
import { offerRecovery } from "../start";
import { ask, confirm, fail, openFile, set, toast, useStore, type Screen } from "../store";
import { BIN, PHONE, SHOW_FILE } from "../platform";
import type { DocRow } from "../types";
import { merge } from "../reader/save";
import { loadInfo, targetsOf, useQueue } from "../convert/queue";
import { Actions } from "../ui/Dialogs";
import { extraDialogs } from "../ui/extra";
import { Btn, Item, Menu, size, when } from "../ui/bits";

export async function openRow(r: DocRow, page?: number) {
  if (r.missing) {
    const a = await ask<"find" | "remove">("missing", { r });
    if (a === "remove") await call("remove_entries", { ids: [r.id] }).then(refresh).catch(fail);
    if (a === "find") {
      const path = await pick({ title: `Find ${r.name}`, filters: [{ name: `${r.kind.toUpperCase()} files`, extensions: [r.kind] }] });
      if (typeof path === "string") await call("locate_file", { id: r.id, path }).then(() => (toast("Found. Tags, bookmarks and reading position were kept."), refresh())).catch(fail);
    }
    return;
  }
  if (r.kind !== "pdf") return openers.other([r.path]);
  const id = await openFile(r.path, { page });
  if (id !== null) void offerRecovery(id);
}
extraDialogs.missing = ({ p, done }) => <><h2>This file was not found</h2><p className="wrap">{`${p.r.path}\n\nIt may have been moved, renamed or deleted, or its drive is not connected.`}</p><Actions><button className="btn" onClick={() => done(null)}>Cancel</button><button className="btn" onClick={() => done("remove")}>Remove from library</button><button className="btn primary" data-focus onClick={() => done("find")}>Find the file…</button></Actions></>;
/** Shows long lists in portions, so that thousands of documents open at once. */
function More({ on }: { on: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const see = new IntersectionObserver((v) => v.some((x) => x.isIntersecting) && on(), { rootMargin: "900px" });
    see.observe(box.current!);
    return () => see.disconnect();
  });
  return <div ref={box} style={{ height: 1 }} />;
}
const folderOf = (r: DocRow) => r.path.slice(0, -r.name.length - 1);
const refresh = () => set((s) => ({ libraryRev: s.libraryRev + 1 }));

export async function importDialog(folder: boolean) {
  const p = await pick({ directory: folder, multiple: true, title: folder ? "Add a folder" : "Add files" });
  if (p) await importPaths(Array.isArray(p) ? p : [p]);
}
export async function importPaths(paths: string[]) {
  const r = await call<{ added: number; skipped: string[] }>("import", { paths }).catch((e) => (fail(e), null));
  if (!r) return;
  toast(`${r.added} ${r.added === 1 ? "document" : "documents"} added${r.skipped.length ? `, ${r.skipped.length} skipped. ${r.skipped[0]}` : ""}`, r.added === 0 && r.skipped.length > 0);
  refresh();
}

const ICONS: Record<string, React.ReactNode> = { sheet: <FileSpreadsheet size={30} />, image: <FileImage size={30} />, slides: <Presentation size={30} /> };
export function Thumb({ r }: { r: DocRow }) {
  const [bad, setBad] = useState(false);
  const can = !bad && !r.missing && ["pdf", "image"].includes(r.category ?? "pdf");
  return <span className="cover">{can ? <img loading="lazy" alt="" src={`${ORIGIN}/thumb/${r.id}?v=${r.mtime}`} onError={() => setBad(true)} /> : <span className="nocover">{ICONS[r.category ?? ""] ?? <FileText size={30} />}<i>{r.kind.toUpperCase()}</i></span>}</span>;
}

const CATS = [["", "All types"], ["pdf", "PDF"], ["word", "Word documents"], ["sheet", "Spreadsheets"], ["slides", "Presentations"], ["text", "Text"], ["image", "Pictures"], ["ebook", "E-books"], ["other", "Other"]];
const SORTS = { name: "Name", opened: "Last opened", mtime: "Changed", added: "Added", created: "Created", size: "Size", pages: "Pages", kind: "Type" };
type SortKey = keyof typeof SORTS;
interface Hit { doc: number; page: number; snippet: string }
interface Coll { id: number; name: string; count: number }
let kept = { grid: true, sort: "name" as SortKey, down: false };

export function Library({ mode }: { mode: Screen }) {
  const rev = useStore((s) => s.libraryRev);
  const [rows, setRows] = useState<DocRow[] | null>(null), [colls, setColls] = useState<Coll[]>([]), [coll, setColl] = useState<number | null>(null);
  const [q, setQ] = useState(""), [cat, setCat] = useState(""), [tag, setTag] = useState(""), [picked, setPicked] = useState<Set<number>>(new Set());
  const [folder, setFolder] = useState(""), [into, setInto] = useState(""), [shown, setShown] = useState(200), info = useQueue().info;
  useEffect(() => void (info ?? loadInfo()), []);
  useEffect(() => setShown(200), [q, cat, tag, folder, into, mode, coll]);
  const [look, setLookRaw] = useState(kept), [hits, setHits] = useState<Hit[] | null>(null), [dups, setDups] = useState<number[][] | null>(null), [index, setIndex] = useState<string | null>(null);
  const setLook = (p: Partial<typeof kept>) => setLookRaw((kept = { ...look, ...p }));
  useEffect(() => {
    call<DocRow[]>("library").then(setRows).catch(fail);
    call<Coll[]>("collections").then(setColls).catch(fail);
  }, [rev]);
  useEffect(() => {
    if (q.trim().length < 3) return setHits(null);
    const t = setTimeout(() => call<Hit[]>("search_library", { query: q }).then(setHits).catch(fail), 250);
    return () => clearTimeout(t);
  }, [q, rev]);
  const byId = useMemo(() => new Map(rows?.map((r) => [r.id, r])), [rows]);
  const list = useMemo(() => {
    const words = q.toLowerCase().split(/\s+/).filter(Boolean), groups = dups && new Map(dups.flatMap((g, i) => g.map((d) => [d, i])));
    let v = (rows ?? []).filter((r) => (mode === "recent" ? r.opened : mode === "favorites" ? r.favorite : mode === "collections" ? coll !== null && r.collections.includes(coll) : true)
      && (!cat || (cat[0] === "." ? `.${r.kind}` === cat : r.category === cat)) && (!folder || folderOf(r) === folder || r.path.startsWith(`${folder}\\`)) && (!into || targetsOf(r.kind).some((t) => t.ext === into)) && (!tag || r.tags.includes(tag)) && words.every((w) => `${r.name} ${r.title ?? ""} ${r.tags.join(" ")}`.toLowerCase().includes(w)) && (!groups || groups.has(r.id)));
    const k = mode === "recent" ? "opened" : look.sort, sign = (mode === "recent" ? true : look.down) ? -1 : 1;
    v = [...v].sort((a, b) => (groups ? groups.get(a.id)! - groups.get(b.id)! : 0) || sign * (k === "name" || k === "kind" ? a[k].localeCompare(b[k], undefined, { numeric: true }) : (a[k] ?? 0) - (b[k] ?? 0)) || a.name.localeCompare(b.name));
    return v;
  }, [rows, q, cat, tag, folder, into, info, mode, coll, look, dups]);
  const kinds = useMemo(() => [...new Set(rows?.map((r) => r.kind))].filter(Boolean).sort(), [rows]), folders = useMemo(() => [...new Set(rows?.map(folderOf))].sort((a, b) => a.localeCompare(b)), [rows]);
  const targets = useMemo(() => [...new Set(kinds.flatMap((k) => targetsOf(k).map((t) => t.ext)))].sort(), [kinds, info]), part = list.slice(0, shown);
  const tags = useMemo(() => [...new Set(rows?.flatMap((r) => r.tags))].sort(), [rows]);
  const chosen = list.filter((r) => picked.has(r.id)), ids = chosen.map((r) => r.id);
  const act = (cmd: string, args: Record<string, unknown>, done?: string) => call<unknown>(cmd, args).then((x) => {
    if (Array.isArray(x) && x.length && typeof x[0] === "string") toast(x.join("\n"), true); else if (done) toast(done);
    setPicked(new Set());
    refresh();
  }).catch(fail);
  const transfer = async (copy: boolean) => {
    const folder = await pick({ directory: true, title: copy ? "Copy to folder" : "Move to folder" });
    if (typeof folder === "string") void act("transfer", { ids, folder, copy }, copy ? "Copied" : "Moved");
  };
  const newColl = async () => {
    const name = await ask<string>("prompt", { title: "New collection", label: "Name", value: "", yes: "Create" });
    if (name) call<Coll[]>("collection_edit", { id: null, name }).then((c) => (setColls(c), setColl(c.find((x) => x.name === name.trim())?.id ?? null))).catch(fail);
  };
  const buildIndex = async () => {
    const id = newId("x");
    setIndex(id);
    const on = channel<{ done: number; total: number; name: string }>((p) => set({ busy: `Reading text ${p.done + 1} of ${p.total}: ${p.name}` }));
    const n = await call<number>("build_index", { id, on }).catch((e) => (fail(e), null));
    setIndex(null);
    set({ busy: null });
    if (n !== null) toast(n ? `Text of ${n} documents can now be searched` : "The search index is up to date");
    refresh();
  };
  const busy = useStore((s) => s.busy);
  const click = (e: React.MouseEvent, r: DocRow) => {
    if (e.ctrlKey || e.shiftKey || picked.size) {
      const n = new Set(picked);
      if (e.shiftKey && picked.size) {
        const a = list.findIndex((x) => picked.has(x.id)), b = list.indexOf(r);
        list.slice(Math.min(a, b), Math.max(a, b) + 1).forEach((x) => n.add(x.id));
      } else n.has(r.id) ? n.delete(r.id) : n.add(r.id);
      return setPicked(n);
    }
    void openRow(r);
  };
  if (!rows) return null;
  const title = { recent: "Recent", all: "All documents", favorites: "Favorites", collections: "Collections" }[mode as "all"];
  const more = (r: DocRow) => (
    <Menu tip={`Actions for ${r.name}`} align="right" button={<MoreHorizontal size={16} />}>
      <Item onClick={() => openRow(r)}>Open</Item>
      <Item onClick={() => act("flag", { ids: [r.id], flag: "pinned", on: !r.pinned })}><Pin size={14} /> {r.pinned ? "Unpin" : "Pin to Home"}</Item>
      <Item onClick={() => setPicked(new Set([r.id]))}>Select</Item>
      <Item onClick={async () => { const name = await ask<string>("prompt", { title: "Rename file", label: "New name", value: r.name, yes: "Rename" }); if (name && name !== r.name) void act("rename_file", { id: r.id, name }); }}><Pencil size={14} /> Rename…</Item>
      {!PHONE && <Item onClick={() => call("reveal", { path: r.path }).catch(fail)}>{SHOW_FILE}</Item>}
      <Item onClick={() => ask("filedetails", { r })}>Details</Item>
    </Menu>
  );
  return (
    <div className="screen">
      <h1>{title}</h1>
      {mode === "collections" && (
        <div className="chips">
          {colls.map((c) => <button key={c.id} className={`chip ${coll === c.id ? "on" : ""}`} aria-pressed={coll === c.id} onClick={() => setColl(c.id)}>{c.name} <i>{c.count}</i></button>)}
          <button className="chip" onClick={newColl}><Plus size={13} /> New collection</button>
          {coll !== null && <>
            <Btn small icon={<Pencil size={13} />} tip="Rename collection" onClick={async () => { const name = await ask<string>("prompt", { title: "Rename collection", label: "Name", value: colls.find((c) => c.id === coll)?.name, yes: "Rename" }); if (name) call<Coll[]>("collection_edit", { id: coll, name }).then(setColls).catch(fail); }} />
            <Btn small icon={<Trash2 size={13} />} tip="Delete collection" onClick={async () => { if (await confirm("Delete this collection?", "The documents in it are not deleted.", "Delete collection", true)) call<Coll[]>("collection_edit", { id: coll, name: null }).then((c) => (setColls(c), setColl(null), refresh())).catch(fail); }} /></>}
        </div>
      )}
      <div className="filters">
        <label className="searchbox"><Search size={15} /><input type="text" placeholder="Search names, tags and indexed text" aria-label="Search library" value={q} onChange={(e) => setQ(e.target.value)} /></label>
        <select aria-label="File type" value={cat} onChange={(e) => setCat(e.target.value)}>{CATS.map(([k, n]) => <option key={k} value={k}>{n}</option>)}{kinds.length > 1 && <optgroup label="By extension">{kinds.map((k) => <option key={k} value={`.${k}`}>.{k}</option>)}</optgroup>}</select>
        {folders.length > 1 && <select aria-label="Folder" className="folder" value={folder} title={folder} onChange={(e) => setFolder(e.target.value)}><option value="">All folders</option>{folders.map((f) => <option key={f} value={f} title={f}>{f.length > 46 ? `…${f.slice(-45)}` : f}</option>)}</select>}
        {features.Convert && targets.length > 0 && <select aria-label="Can be converted to" value={into} onChange={(e) => setInto(e.target.value)}><option value="">Any conversion</option>{targets.map((t) => <option key={t} value={t}>Converts to {t.toUpperCase()}</option>)}</select>}
        {tags.length > 0 && <select aria-label="Tag" value={tag} onChange={(e) => setTag(e.target.value)}><option value="">All tags</option>{tags.map((t) => <option key={t}>{t}</option>)}</select>}
        {mode !== "recent" && <Menu tip="Sort" button={<><ArrowDownUp size={15} />{SORTS[look.sort]}<ChevronDown size={13} /></>}>{(Object.keys(SORTS) as SortKey[]).map((k) => <Item key={k} on={look.sort === k} onClick={() => setLook(look.sort === k ? { down: !look.down } : { sort: k, down: k !== "name" && k !== "kind" })}>{SORTS[k]}{look.sort === k ? (look.down ? ", descending" : ", ascending") : ""}</Item>)}</Menu>}
        {!PHONE && <><Btn icon={<LayoutGrid size={16} />} tip="Grid" on={look.grid} onClick={() => setLook({ grid: true })} /><Btn icon={<List size={16} />} tip="List" on={!look.grid} onClick={() => setLook({ grid: false })} /></>}
        <span className="grow" />
        {mode === "all" && <Menu tip="Add documents" align="right" button={<><FolderPlus size={16} />Add<ChevronDown size={13} /></>}><Item onClick={() => importDialog(false)}>Add files…</Item>{!PHONE && <Item onClick={() => importDialog(true)}>Add a folder…</Item>}</Menu>}
        <Menu tip="Library tools" align="right" button={<MoreHorizontal size={17} />}>
          <Item onClick={buildIndex} disabled={!!index}>Make text searchable</Item>
          <Item onClick={async () => { if (dups) return setDups(null); const d = await call<number[][]>("duplicates").catch((e) => (fail(e), null)); if (d && !d.length) toast("No duplicate files found"); else setDups(d); }}>{dups ? "Show all files" : "Find duplicate files"}</Item>
          {mode === "recent" && <Item onClick={async () => { if (await confirm("Clear the recent list?", "Files, bookmarks and favorites are kept.", "Clear list")) void act("forget_recent", { ids: null }); }}>Clear recent list</Item>}
        </Menu>
      </div>
      {busy && <div className="notice" role="status">{busy}{index && <Btn small label="Stop" onClick={() => call("cancel", { ids: [index] })} />}</div>}
      {dups && <div className="notice">Showing {dups.length} {dups.length === 1 ? "group" : "groups"} of identical files. <Btn small label="Show all files" onClick={() => setDups(null)} /></div>}
      {picked.size > 0 && (
        <div className="notice select" role="toolbar" aria-label="Selected documents">
          <b>{chosen.length} selected</b>
          <Btn small icon={<Star size={14} />} label="Favorite" onClick={() => act("flag", { ids, flag: "favorite", on: !chosen.every((r) => r.favorite) })} />
          <Btn small label="Tags…" onClick={async () => {
            const have = [...new Set(chosen.flatMap((r) => r.tags))];
            const v = await ask<string>("prompt", { title: "Tags", label: "Separate tags with commas", value: have.join(", "), yes: "Apply", optional: true });
            if (v === null) return;
            const add = v.split(",").map((x) => x.trim()).filter(Boolean);
            void act("tag", { ids, add, remove: have.filter((h) => !add.includes(h)) });
          }} />
          <Menu tip="Add to collection" button={<>Collection<ChevronDown size={13} /></>}>
            {colls.map((c) => <Item key={c.id} onClick={() => act("collection_file", { collection: c.id, ids, on: true }, `Added to ${c.name}`)}>{c.name}</Item>)}
            {mode === "collections" && coll !== null && <Item onClick={() => act("collection_file", { collection: coll, ids, on: false })}>Remove from this collection</Item>}
            <Item onClick={newColl}>New collection…</Item>
          </Menu>
          {features.Convert && <Btn small label="Convert…" onClick={() => { openers.other(chosen.map((r) => r.path)); }} />}
          {chosen.length > 1 && chosen.every((r) => r.kind === "pdf") && <Btn small label="Merge…" onClick={() => merge(chosen.map((r) => r.path))} />}
          {!PHONE && <><Btn small icon={<Copy size={14} />} label="Copy to…" onClick={() => transfer(true)} /><Btn small label="Move to…" onClick={() => transfer(false)} /></>}
          {!PHONE && <Btn small label="Remove from library" onClick={async () => { if (await confirm("Remove from the library?", `${chosen.length} ${chosen.length === 1 ? "entry is" : "entries are"} removed with their tags, bookmarks and reading position. The files stay on disk.`, "Remove")) void act("remove_entries", { ids }); }} />}
          <Btn small icon={<Trash2 size={14} />} label="Delete files" onClick={async () => { const n = `${chosen.length} ${chosen.length === 1 ? "file" : "files"}`, which = chosen.slice(0, 8).map((r) => (PHONE ? r.name : r.path)).join("\n") + (chosen.length > 8 ? `\nand ${chosen.length - 8} more` : "");
            if (PHONE ? await confirm(`Delete ${n} from OfflinePDF?`, `${which}\n\nThis cannot be undone. Files that you opened from other places on the phone stay there, without the changes you made here.`, "Delete", true) : await confirm(`Move ${n} to the ${BIN}?`, which, `Move to ${BIN}`, true)) void act("recycle", { ids }, PHONE ? "Deleted" : `Moved to the ${BIN}`); }} />
          <span className="grow" /><Btn small label="Select all" onClick={() => setPicked(new Set(list.map((r) => r.id)))} /><Btn small label="Clear" onClick={() => setPicked(new Set())} />
        </div>
      )}
      {hits && hits.length > 0 && <section><h2>Found in text</h2><ul className="plain hits">{hits.slice(0, 30).map((h, i) => { const r = byId.get(h.doc); return r && <li key={i}><button onClick={() => openRow(r, h.page)}><b>{r.name}</b>, page {h.page + 1}<span>{h.snippet.split(/[\u0002\u0003]/).map((s, j) => (j % 2 ? <mark key={j}>{s}</mark> : s))}</span></button></li>; })}</ul></section>}
      {!list.length ? <div className="empty big">{mode === "collections" && coll === null ? "Choose a collection, or make a new one to group documents." : mode === "favorites" ? "Star a document to find it here." : q || cat || tag || folder || into ? "Nothing matches these filters." : "Nothing here yet."}</div>
        : look.grid ? <div className="cards big">{part.map((r) => (
          <div key={r.id} className={`card ${picked.has(r.id) ? "picked" : ""} ${r.missing ? "missing" : ""}`} data-doc-row={r.id}>
            <button className="cardmain" onClick={(e) => click(e, r)} title={r.path}><Thumb r={r} /><b className="clip">{r.name}</b><span className="muted">{r.missing ? "File not found" : [r.pages && `${r.pages} pages`, size(r.size)].filter(Boolean).join(", ")}</span>{r.tags.length > 0 && <span className="tags">{r.tags.map((t) => <i key={t}>{t}</i>)}</span>}</button>
            <span className="cardacts"><Btn small icon={<Star size={15} fill={r.favorite ? "currentColor" : "none"} />} tip={r.favorite ? "Remove from favorites" : "Add to favorites"} on={r.favorite} onClick={() => act("flag", { ids: [r.id], flag: "favorite", on: !r.favorite })} />{more(r)}</span>
          </div>))}</div>
        : <table className="files"><thead><tr><th>Name</th><th>Type</th><th>Pages</th><th>Size</th><th>Changed</th><th>Last opened</th><th /></tr></thead><tbody>{part.map((r) => (
          <tr key={r.id} className={`${picked.has(r.id) ? "picked" : ""} ${r.missing ? "missing" : ""}`} data-doc-row={r.id}><td><button className="label" onClick={(e) => click(e, r)} title={r.path}>{r.name}</button>{r.tags.map((t) => <i key={t} className="tag">{t}</i>)}</td><td>{r.kind.toUpperCase()}</td><td>{r.pages ?? ""}</td><td>{size(r.size)}</td><td>{when(r.mtime)}</td><td>{when(r.opened)}</td>
            <td className="acts"><Btn small icon={<Star size={15} fill={r.favorite ? "currentColor" : "none"} />} tip={r.favorite ? "Remove from favorites" : "Add to favorites"} on={r.favorite} onClick={() => act("flag", { ids: [r.id], flag: "favorite", on: !r.favorite })} />{more(r)}</td></tr>))}</tbody></table>}
      {part.length < list.length && <More on={() => setShown((n) => n + 200)} />}
    </div>
  );
}
