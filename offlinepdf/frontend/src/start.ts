import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { call } from "./api";
import { ask, closeMany, confirm, fail, flushView, get, hooks, openFile, patchTab, set, setUi, tabOf, toast } from "./store";
import type { DocRow, DocState, UiSettings } from "./types";
import { applyState } from "./store";
import { PHONE } from "./platform";
import { startPhone } from "./phone";
import { openPaths } from "./commands";

interface Startup { settings: { ui?: Partial<UiSettings>; tabs?: { paths: string[]; active: string | null }; closed?: { path: string; name: string }[] }; files: string[]; recents: DocRow[]; recoverable: string[]; databaseReplaced: string | null; version: string }

export async function start() {
  try {
    const s = await call<Startup>("startup");
    set((x) => ({ ui: { ...x.ui, ...s.settings.ui }, closed: s.settings.closed ?? [], recents: s.recents, version: s.version, ready: true }));
    if (s.databaseReplaced) toast(`The library database was damaged. A new one was started and the old one kept at ${s.databaseReplaced}`, true);
    const kept = sessionStorage.getItem("restored");
    if (kept) (sessionStorage.removeItem("restored"), toast("The library was restored. The earlier one was kept.", false, { label: "Show in folder", run: () => void call("reveal", { path: kept }).catch(fail) }));
    // A file the user just opened comes before restoring the last session.
    await openPaths(s.files);
    if (get().ui.restoreTabs && s.settings.tabs) {
      const { paths, active } = s.settings.tabs;
      const known = new Set(s.recents.map((r) => r.path));
      for (const p of paths) if (known.has(p) || s.recoverable.includes(p)) await openFile(p, { background: s.files.length > 0 || p !== active });
      if (!s.files.length && get().active === null && get().tabs.length) set({ active: get().tabs[0].id });
    }
    for (const t of get().tabs) if (t.recovery) void offerRecovery(t.id);
  } catch (e) {
    set({ ready: true });
    fail(e);
  }

  if (PHONE) return startPhone();
  await listen("open-files", async () => {
    const s = await call<Startup>("startup");
    await openPaths(s.files);
  });
  await getCurrentWebview().onDragDropEvent((e) => {
    document.body.classList.toggle("dropping", e.payload.type === "enter" || e.payload.type === "over");
    if (e.payload.type === "drop") {
      const paths = e.payload.paths;
      const to = document.elementFromPoint(e.payload.position.x / devicePixelRatio, e.payload.position.y / devicePixelRatio)?.closest("[data-drop]");
      if (to) to.dispatchEvent(new CustomEvent("files", { detail: paths }));
      else void openPaths(paths);
    }
  });
  const w = getCurrentWindow();
  await w.onCloseRequested(async (e) => {
    e.preventDefault();
    if (hooks.busy() && !(await confirm("Stop the conversions?", "Files are still being converted. Closing OfflinePDF stops them; finished files stay.", "Stop and close"))) return;
    if (!(await hooks.leaveForm())) return;
    const dirty = get().tabs.filter((t) => t.state.dirty).map((t) => t.id);
    await Promise.all(get().tabs.map((t) => flushView(t.id)));
    // Only unsaved documents are closed one by one; the rest reopen next time.
    const { tabs, active } = get();
    if (dirty.length && !(await closeMany(dirty))) return;
    const list = tabs.map((t) => t.path), act = tabs.find((t) => t.id === active)?.path ?? null;
    await call("set_setting", { key: "tabs", value: { paths: list, active: act } }).catch(() => undefined);
    await w.destroy();
  });
  window.addEventListener("focus", async () => {
    if (!get().tabs.length) return;
    const list = await call<[number, "changed" | "missing"][]>("check_files").catch(() => []);
    for (const t of get().tabs) {
      const now = list.find((x) => x[0] === t.id)?.[1] ?? "ok";
      if (now !== t.disk) patchTab(t.id, { disk: now });
    }
  });
}

export async function offerRecovery(id: number) {
  const t = tabOf(id);
  if (!t?.recovery) return;
  patchTab(id, { recovery: false });
  const yes = await ask<boolean>("confirm", { title: "Restore unsaved edits?", body: `OfflinePDF closed before your edits to ${t.name} were saved.`, yes: "Restore edits", no: "Discard them" });
  if (yes === null) return;
  await call<DocState>("recover", { doc: id, accept: yes }).then(applyState).catch(fail);
}
export { setUi };
