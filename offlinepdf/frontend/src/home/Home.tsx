import { useEffect, useState } from "react";
import { Combine, FileText, FolderInput, FolderOpen, Wand2 } from "lucide-react";
import { call } from "../api";
import { openDialog } from "../commands";
import { features } from "../features";
import { fail, set, useStore } from "../store";
import { keyName, PHONE } from "../platform";
import type { DocRow } from "../types";
import { when } from "../ui/bits";
import { merge } from "../reader/save";
import { importDialog, openRow, Thumb } from "./Library";

interface Conversion { id: number; source: string; target: string; outputs: string[]; status: string; started: number }
export function Home() {
  const rev = useStore((s) => s.libraryRev);
  const [rows, setRows] = useState<DocRow[] | null>(null), [conv, setConv] = useState<Conversion[]>([]);
  useEffect(() => {
    call<DocRow[]>("library").then(setRows).catch(fail);
    if (features.Convert) call<Conversion[]>("conversion_history", { limit: 5 }).then(setConv).catch(fail);
  }, [rev]);
  if (!rows) return null;
  const recent = rows.filter((r) => r.opened).sort((a, b) => b.opened! - a.opened!), pinned = rows.filter((r) => r.pinned);
  const reading = recent.filter((r) => r.kind === "pdf" && r.pages && r.page > 0 && r.page < r.pages - 1 && !r.missing).slice(0, 4);
  return (
    <div className="screen">
      <h1>Home</h1>
      <div className="quick">
        <button onClick={openDialog}><FolderOpen size={20} /><b>Open a PDF</b><span>{PHONE ? "From this phone or a cloud app" : keyName("Ctrl+O, or drop files anywhere")}</span></button>
        {!PHONE && <button onClick={() => importDialog(true)}><FolderInput size={20} /><b>Add a folder</b><span>List its documents in your library</span></button>}
        <button onClick={() => merge()}><Combine size={20} /><b>Merge PDFs</b><span>Join files, or only some of their pages</span></button>
        {features.Convert && <button onClick={() => set({ screen: "convert" })}><Wand2 size={20} /><b>Convert files</b><span>PDF, Office, pictures and text</span></button>}
      </div>
      {!rows.length && <div className="empty big"><FileText size={34} /><h2>Your documents will appear here</h2><p>Everything stays on this {PHONE ? "phone" : "computer"}. Nothing is uploaded.</p></div>}
      {reading.length > 0 && <section><h2>Continue reading</h2><div className="cards">{reading.map((r) => <Card key={r.id} r={r} progress />)}</div></section>}
      {pinned.length > 0 && <section><h2>Pinned</h2><div className="cards">{pinned.map((r) => <Card key={r.id} r={r} />)}</div></section>}
      {recent.length > 0 && <section><h2>Recently opened <button className="textbtn" onClick={() => set({ screen: "recent" })}>See all</button></h2><div className="cards">{recent.slice(0, 8).map((r) => <Card key={r.id} r={r} />)}</div></section>}
      {conv.length > 0 && <section><h2>Recent conversions</h2><ul className="plain">{conv.map((c) => <li key={c.id}>{c.source.split(/[\\/]/).pop()} to {c.target.toUpperCase()}: {c.status}, {when(c.started)}{c.outputs[0] && <button className="textbtn" onClick={() => call("reveal", { path: c.outputs[0] }).catch(fail)}>Show in folder</button>}</li>)}</ul></section>}
    </div>
  );
}
function Card({ r, progress }: { r: DocRow; progress?: boolean }) {
  return (
    <button className="card" onClick={() => openRow(r)} title={r.path}>
      <Thumb r={r} /><b className="clip">{r.name}</b>
      {progress ? <><span className="muted">Page {r.page + 1} of {r.pages}</span><progress value={r.page + 1} max={r.pages!} aria-label="Reading progress" /></> : <span className="muted">{r.missing ? "File not found" : when(r.opened ?? r.added)}</span>}
    </button>
  );
}
