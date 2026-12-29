import { useEffect, useState } from "react";
import { pick, pickSave } from "../files";
import { call } from "../api";
import { closeMany, confirm, fail, get, hooks, setUi, toast, useStore } from "../store";
import { PHONE, WINDOWS } from "../platform";
import type { UiSettings } from "../types";
import { size } from "../ui/bits";
import { settingsExtras } from "./extras";

interface Stats { memory: { bytes: number; limit: number; entries: number; hits: number; misses: number; evicted: number }; previews: number; thumbs: number; database: number; dataFolder: string; renders: number }
async function restore() {
  if (hooks.busy()) return toast("Wait until the running conversions are finished.");
  const from = await pick({ title: "Restore library", filters: [{ name: "Library backup", extensions: ["db"] }] });
  if (typeof from !== "string") return;
  if (!(await confirm("Replace the library with this backup?", "Tags, bookmarks, collections, reading positions and settings return to the state of the backup. Your documents are not touched. The current library is kept as a file, so you can go back.", "Replace"))) return;
  if (!(await closeMany(get().tabs.map((t) => t.id)))) return;
  const kept = await call<string>("restore_library", { from });
  sessionStorage.setItem("restored", kept);
  location.reload();
}
export function Settings() {
  const ui = useStore((s) => s.ui), version = useStore((s) => s.version);
  const [st, setSt] = useState<Stats | null>(null);
  const load = () => call<Stats>("stats").then(setSt).catch(fail);
  useEffect(() => void load(), []);
  const sel = <K extends keyof UiSettings>(k: K, label: string, opts: [UiSettings[K] & (string | number), string][]) => (
    <label className="setting"><span>{label}</span><select value={ui[k] as string} onChange={(e) => setUi({ [k]: typeof ui[k] === "number" ? +e.target.value : e.target.value } as Partial<UiSettings>)}>{opts.map(([v, n]) => <option key={v} value={v}>{n}</option>)}</select></label>
  );
  return (
    <div className="screen narrow">
      <h1>Settings</h1>
      <section><h2>Appearance</h2>
        {sel("theme", "Theme", [["system", WINDOWS ? "Same as Windows" : "Same as the system"], ["light", "Light"], ["dark", "Dark"], ["contrast", "High contrast"]])}
        {sel("paper", "Page color while reading", [["normal", "White"], ["sepia", "Sepia"], ["dark", "Dark"]])}
        <label className="setting"><span>Background around pages</span><span className="row">{ui.background && <button className="textbtn" onClick={() => setUi({ background: null })}>Use theme color</button>}<input type="color" value={ui.background ?? "#d9d7d0"} onChange={(e) => setUi({ background: e.target.value })} /></span></label>
      </section>
      <section><h2>Reading</h2>
        {sel("defaultFit", "New documents open at", [["width", "Fit width"], ["page", "Fit page"], ["none", "100%"]])}
        <label className="setting"><span>Reopen last tabs at start</span><input type="checkbox" checked={ui.restoreTabs} onChange={(e) => setUi({ restoreTabs: e.target.checked })} /></label>
      </section>
      {settingsExtras.map((X, i) => <X key={i} />)}
      <section><h2>Storage</h2>
        {sel("memoryMb", "Memory for rendered pages", [...(PHONE ? [[32, "32 MB"], [64, "64 MB"]] as [number, string][] : []), [128, "128 MB"], [256, "256 MB"], [512, "512 MB"], [1024, "1 GB"]])}
        {sel("diskMb", "Disk space for previews (applied at next start)", [[64, "64 MB"], [256, "256 MB"], [1024, "1 GB"]])}
        {st && <dl><dt>Page memory in use</dt><dd>{size(st.memory.bytes)} of {size(st.memory.limit)}</dd><dt>Previews and thumbnails</dt><dd>{size(st.previews + st.thumbs)}</dd><dt>Library database</dt><dd>{size(st.database)}</dd><dt>Folder</dt><dd className="wrap">{st.dataFolder}</dd></dl>}
        <div className="row"><button className="btn" onClick={() => call("clear_cache").then(() => (toast("Cache cleared. Your documents were not touched."), load())).catch(fail)}>Clear cache</button>
          {!PHONE && <><button className="btn" onClick={async () => { const to = await pickSave({ title: "Back up library", defaultPath: "OfflinePDF library.db", filters: [{ name: "Library backup", extensions: ["db"] }] }); if (to) call("backup_library", { to }).then(() => toast("Library backed up")).catch(fail); }}>Back up library…</button>
          <button className="btn" onClick={() => void restore().catch(fail)}>Restore library…</button></>}</div>
      </section>
      <section><h2>About</h2><p>OfflinePDF {version}. It works without the internet: no account, no uploads, no usage reports. Web links open in your browser only after you confirm.</p><Licenses /></section>
    </div>
  );
}

/** Notices that the licences of the libraries inside the app ask for. */
function Licenses() {
  const [text, setText] = useState("");
  const load = () => text || fetch("/licenses.txt").then((r) => r.text()).then(setText).catch(fail);
  return <details onToggle={(e) => e.currentTarget.open && void load()}><summary>Open-source licences</summary><pre className="licenses" tabIndex={0}>{text}</pre></details>;
}
