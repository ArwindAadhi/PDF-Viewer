import { pick } from "./files";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { call } from "./api";
import { offerRecovery } from "./start";
import { activeTab, closeTab, edit, fail, get, goTo, hooks, openFile, patchTab, reopenClosed, set, setFit, setUi, setView, settle, showHit, tabOf, toast, undo } from "./store";
import { copySelection, selectAll } from "./reader/actions";
import { remove } from "./reader/annots";
import { PHONE } from "./platform";
import { viewports } from "./reader/Viewport";
import type { Bookmark } from "./types";

/** Non-PDF files; the conversion feature replaces this. */
export const openers: { other: (paths: string[]) => void } = { other: (p) => toast(`Only PDF files can be opened: ${p[0].split(/[\\/]/).pop()}`, true) };

export async function openPaths(paths: string[]) {
  const pdf = paths.filter((p) => /\.pdf$/i.test(p)), other = paths.filter((p) => !/\.pdf$/i.test(p));
  for (const p of pdf) {
    const id = await openFile(p);
    if (id !== null) void offerRecovery(id);
  }
  if (other.length) openers.other(other);
}
export async function openDialog() {
  const r = await pick({ multiple: true, title: "Open PDF", filters: [{ name: "PDF documents", extensions: ["pdf"] }] });
  if (r) await openPaths(Array.isArray(r) ? r : [r]);
}

export async function setFullscreen(on: boolean) {
  await getCurrentWindow().setFullscreen(on).catch(fail);
}
let before: { fit: "width" | "page" | "none"; continuous: boolean; spread: boolean; zoom: number } | null = null;
export async function present(on: boolean) {
  const t = activeTab();
  if (!t) return;
  if (on) {
    before = { fit: t.view.fit, continuous: t.view.continuous, spread: t.view.spread, zoom: t.view.zoom };
    set({ chrome: "present", searchOpen: false, tool: "select", split: null });
    setView(t.id, { fit: "page", continuous: false, spread: false });
  } else {
    set({ chrome: "full" });
    if (before) setView(t.id, before);
    before = null;
  }
  await setFullscreen(on);
}
export async function toggleBookmark() {
  const t = activeTab();
  if (!t) return;
  const here = t.marks.find((m) => m.page === t.view.page);
  const marks = await (here ? call<Bookmark[]>("edit_bookmark", { doc: t.id, id: here.id, title: null }) : call<Bookmark[]>("add_bookmark", { doc: t.id, page: t.view.page, title: `Page ${t.view.page + 1}` })).catch((e) => (fail(e), null));
  if (marks) patchTab(t.id, { marks });
}
export const rotateView = (by: number) => {
  const t = activeTab();
  if (t) void edit(t.id, { op: "rotate", pages: t.picked.length ? t.picked : [t.state.pages[t.view.page].uid], by });
};

const typing = (e: KeyboardEvent) => (e.target as Element)?.closest?.("input, textarea, select, [contenteditable=true]");

export function onKey(e: KeyboardEvent) {
  const s = get(), t = activeTab(), c = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
  const did = (f: () => unknown) => {
    e.preventDefault();
    f();
  };
  if (s.dialogs.length || s.blocking) return void (c && e.preventDefault());
  if (c && k === "o") return did(openDialog);
  if (c && e.shiftKey && k === "t") return did(reopenClosed);
  if (e.key === "F1") return did(() => set((x) => ({ dialogs: [...x.dialogs, { id: -1, kind: "keys", props: {}, done: () => set((y) => ({ dialogs: y.dialogs.filter((d) => d.id !== -1) })) }] })));
  if (c && k === "tab") {
    const ids = [null, ...s.tabs.map((x) => x.id)];
    return did(() => set({ active: ids[(ids.indexOf(s.active) + (e.shiftKey ? ids.length - 1 : 1)) % ids.length] }));
  }
  if (e.key === "F11") return did(async () => setFullscreen(!(await getCurrentWindow().isFullscreen())));
  if (!t) return;
  const v = viewports.get(t.id);
  if (c && k === "w") return did(() => closeTab(t.id));
  if (c && k === "f") return did(() => (set({ searchOpen: true, chrome: s.chrome === "present" ? s.chrome : "full" }), setTimeout(() => document.querySelector<HTMLInputElement>("#find")?.select(), 30)));
  if (c && k === "s") return did(() => hooks.save(t.id, e.shiftKey));
  if (c && k === "p") return did(() => settle().then(() => hooks.print(t.id)));
  if (e.key === "F3" || (c && k === "g")) return did(() => t.search && showHit(t.id, t.search.at + (e.shiftKey ? -1 : 1)));
  if (c && (k === "=" || k === "+")) return did(() => v?.zoomBy(1.2));
  if (c && k === "-") return did(() => v?.zoomBy(1 / 1.2));
  if (c && k === "0") return did(() => setFit(t.id, "width"));
  if (c && k === "1") return did(() => setFit(t.id, "page"));
  if (c && k === "2") return did(() => v?.zoomTo(1));
  if (e.key === "Escape") {
    if (s.chrome === "present") return did(() => present(false));
    if (s.selected || s.tool !== "select") return did(() => set({ selected: null, tool: "select" }));
    if (s.searchOpen) return did(() => (set({ searchOpen: false }), patchTab(t.id, { search: null })));
    if (s.chrome === "reading") return did(() => set({ chrome: "full" }));
    return;
  }
  // Everything below would interfere with typing, such as Home and arrows in the page box.
  if (typing(e)) return;
  if (c && k === "z") return did(() => undo(t.id, e.shiftKey));
  if (c && k === "y") return did(() => undo(t.id, true));
  if (c && k === "c") return did(() => copySelection(t.id));
  if (c && k === "a") return did(() => selectAll(t.id));
  if (c && k === "b") return did(toggleBookmark);
  if (c && k === "h") return did(() => set({ chrome: s.chrome === "reading" ? "full" : "reading" }));
  if (c && k === "r") return did(() => rotateView(e.shiftKey ? -1 : 1));
  if (e.key === "F5") return did(() => present(s.chrome !== "present"));
  if (e.key === "F4") return did(() => setUi({ panel: !s.ui.panel }));
  if ((e.key === "Delete" || e.key === "Backspace") && s.selected) return did(() => remove(t.id, s.selected!));
  if (c || e.altKey) return;
  const el = v?.el, single = !t.view.continuous;
  const last = t.state.pages.length - 1;
  switch (e.key) {
    case "ArrowRight": case "PageDown": return did(() => v?.step(1));
    case "ArrowLeft": case "PageUp": return did(() => v?.step(-1));
    case "Home": return did(() => goTo(t.id, 0));
    case "End": return did(() => goTo(t.id, last));
    case "ArrowDown": return did(() => (single && el && el.scrollTop + el.clientHeight >= el.scrollHeight - 1 ? v?.step(1) : el?.scrollBy(0, 60)));
    case "ArrowUp": return did(() => (single && el && el.scrollTop <= 0 ? v?.step(-1) : el?.scrollBy(0, -60)));
    case " ": return did(() => (s.chrome === "present" || single ? v?.step(e.shiftKey ? -1 : 1) : el?.scrollBy(0, (e.shiftKey ? -1 : 1) * el.clientHeight * 0.9)));
  }
  const tools: Record<string, typeof s.tool> = { v: "select", h: "hand", p: "ink", t: "text", n: "note", e: "eraser", ...(PHONE ? {} : { x: "edittext" }) };
  if (tools[k] && s.chrome !== "present") return did(() => set({ tool: tools[k], annotBar: s.annotBar || !["v", "h", "x"].includes(k) }));
  void tabOf;
}
