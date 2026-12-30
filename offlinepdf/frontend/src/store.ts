import { useSyncExternalStore } from "react";
import { call, channel, errorOf, newId } from "./api";
import { PHONE } from "./platform";
import type { DocRow, DocState, Fit, Opened, SearchBatch, Tab, UiSettings, View } from "./types";

export type Screen = "home" | "recent" | "all" | "favorites" | "collections" | "convert" | "settings";
export type Tool = "select" | "hand" | "highlight" | "underline" | "strikeout" | "ink" | "marker" | "eraser" | "text" | "note" | "rect" | "ellipse" | "line" | "arrow" | "image" | "sign" | "edittext";
export interface ToolStyle { color: string; width: number; opacity: number; size: number; fill: string | null }
export interface Dialog { id: number; kind: string; props: Record<string, unknown>; done: (v: unknown) => void }
export interface State {
  ready: boolean; version: string; screen: Screen; tabs: Tab[]; active: number | null; split: number | null; syncScroll: boolean;
  ui: UiSettings; recents: DocRow[]; closed: { path: string; name: string }[]; toasts: { id: number; text: string; bad: boolean; action?: { label: string; run: () => void } }[];
  dialogs: Dialog[]; chrome: "full" | "reading" | "present"; searchOpen: boolean; tool: Tool; styles: Record<string, ToolStyle>; editPages: boolean; annotBar: boolean;
  selected: string | null; image: { key: string; w: number; h: number } | null; libraryRev: number; busy: string | null; blocking: string | null; /** shown while text of the PDF is edited */ textNote: { text: string; warn: boolean } | null; /** document whose XFA form is open */ xfa: number | null; diagnostics: boolean;
}
const style = (color: string, width = 2, opacity = 1, size = 12): ToolStyle => ({ color, width, opacity, size, fill: null });
let state: State = {
  ready: false, version: "", screen: "home", tabs: [], active: null, split: null, syncScroll: false, recents: [], closed: [], toasts: [], dialogs: [],
  chrome: "full", searchOpen: false, tool: "select", editPages: false, annotBar: false, selected: null, image: null, libraryRev: 0, busy: null, blocking: null, textNote: null, xfa: null, diagnostics: false,
  ui: { theme: "system", paper: "normal", background: null, panel: !PHONE, panelTab: "pages", panelWidth: 256, memoryMb: PHONE ? 64 : 256, diskMb: PHONE ? 64 : 256, restoreTabs: true, defaultFit: "width", officeFolder: "", tesseractFolder: "", ocrLanguage: "" },
  styles: {
    highlight: style("#ffd84d", 1, 0.45), underline: style("#2e7d4f", 1.2), strikeout: style("#c8372d", 1.2), ink: style("#1f4fa3", 2), marker: style("#ffd84d", 12, 0.4),
    text: style("#1a1a1a", 1, 1, 14), note: style("#f2b632", 1), rect: style("#c8372d", 2), ellipse: style("#c8372d", 2), line: style("#c8372d", 2), arrow: style("#c8372d", 2),
  },
};
const subs = new Set<() => void>();
export const get = () => state;
export function set(p: Partial<State> | ((s: State) => Partial<State>)) {
  state = { ...state, ...(typeof p === "function" ? p(state) : p) };
  subs.forEach((f) => f());
}
export function useStore<T>(pick: (s: State) => T): T {
  return useSyncExternalStore((f) => (subs.add(f), () => void subs.delete(f)), () => pick(state));
}

export const tabOf = (id: number | null) => state.tabs.find((t) => t.id === id) ?? null;
export const activeTab = () => tabOf(state.active);
export function patchTab(id: number, p: Partial<Tab> | ((t: Tab) => Partial<Tab>)) {
  set((s) => ({ tabs: s.tabs.map((t) => (t.id === id ? { ...t, ...(typeof p === "function" ? p(t) : p) } : t)) }));
}

let uid = 1;
export function toast(text: string, bad = false, action?: { label: string; run: () => void }) {
  const id = uid++;
  set((s) => ({ toasts: [...s.toasts.slice(-3), { id, text, bad, action }] }));
  setTimeout(() => dismiss(id), bad || action ? 9000 : 3500);
}
export const dismiss = (id: number) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
export const fail = (e: unknown) => {
  const x = errorOf(e);
  if (x.code !== "cancelled") toast(x.message, true);
};

export function ask<T>(kind: string, props: Record<string, unknown> = {}): Promise<T | null> {
  return new Promise((resolve) => {
    const id = uid++;
    const done = (v: unknown) => {
      set((s) => ({ dialogs: s.dialogs.filter((d) => d.id !== id) }));
      resolve(v as T | null);
    };
    set((s) => ({ dialogs: [...s.dialogs, { id, kind, props, done }] }));
  });
}
export const confirm = (title: string, body: string, yes: string, danger = false) => ask<boolean>("confirm", { title, body, yes, danger }).then(Boolean);

let uiTimer = 0;
export function setUi(p: Partial<UiSettings>) {
  set((s) => ({ ui: { ...s.ui, ...p } }));
  clearTimeout(uiTimer);
  uiTimer = window.setTimeout(() => void saveUi().catch(fail), 250);
}
export function saveUi() {
  clearTimeout(uiTimer);
  return call("set_setting", { key: "ui", value: state.ui });
}

// ---- timing, read by the diagnostics panel and the benchmark -------------------------------------------------
export interface OpenTiming { path: string; start: number; opened?: number; first?: number; sharp?: number; source?: string }
export const timings: OpenTiming[] = [];
export const timingFor = (doc: number) => timings.find((t) => (t as OpenTiming & { doc?: number }).doc === doc);

// ---- documents -----------------------------------------------------------------------------------------------
const defaultView = (): View => ({ page: 0, fy: 0, zoom: 1, fit: state.ui.defaultFit, spread: false, cover: true, continuous: true });

export async function openFile(path: string, o: { background?: boolean; page?: number } = {}): Promise<number | null> {
  const timing: OpenTiming & { doc?: number } = { path, start: performance.now() };
  let password: string | undefined;
  for (let tries = 0; ; tries++) {
    try {
      const r = await call<Opened>("open_document", { path, password });
      timing.opened = performance.now();
      timing.doc = r.state.id;
      timings.push(timing);
      if (timings.length > 200) timings.shift();
      const n = r.state.pages.length;
      const view = { ...defaultView(), ...(r.row.view ?? {}) };
      view.page = Math.min(o.page ?? view.page, n - 1);
      if (o.page !== undefined) view.fy = 0;
      const tab: Tab = {
        id: r.state.id, db: r.row.id, path: r.row.path, name: r.row.name, encrypted: r.encrypted, state: r.state, view, jump: null, search: null, sel: null,
        disk: "ok", picked: [], marks: [], recovery: r.recovery, form: 0,
      };
      set((s) => ({ tabs: [...s.tabs, tab], active: o.background ? s.active : tab.id, closed: s.closed.filter((c) => c.path !== tab.path) }));
      if (!r.sizesExact) void call<DocState>("load_sizes", { doc: tab.id }).then(applyState).catch(fail);
      void call<Tab["marks"]>("bookmarks", { doc: tab.id }).then((marks) => patchTab(tab.id, { marks })).catch(fail);
      void call<number>("form_type", { doc: tab.id }).then((form) => form && patchTab(tab.id, { form })).catch(() => undefined);
      saveTabs();
      return tab.id;
    } catch (e) {
      const x = errorOf(e);
      if (x.code === "already-open") {
        const id = Number(x.message);
        if (!o.background) set({ active: id });
        if (o.page !== undefined) goTo(id, o.page);
        return id;
      }
      if (x.code === "password") {
        const p = await ask<string>("password", { name: path.split(/[\\/]/).pop(), wrong: tries > 0 });
        if (p === null) return null;
        password = p;
        timing.start = performance.now(); // typing time is not opening time
        continue;
      }
      fail(e);
      return null;
    }
  }
}

export function applyState(s: DocState) {
  const t = tabOf(s.id);
  if (!t || s.rev < t.state.rev) return;
  const alive = new Set(s.pages.map((p) => p.uid));
  const at = t.state.pages[t.view.page]?.uid;
  // Stay on the same page when others are added, moved or removed around it.
  let page = s.pages.findIndex((p) => p.uid === at);
  if (page < 0) page = Math.min(t.view.page, s.pages.length - 1);
  const same = s.pages.length === t.state.pages.length && s.pages.every((p, i) => p.uid === t.state.pages[i].uid && p.key === t.state.pages[i].key && p.w === t.state.pages[i].w && p.h === t.state.pages[i].h);
  const moved = s.pages.length !== t.state.pages.length || s.pages.some((p, i) => p.uid !== t.state.pages[i].uid);
  patchTab(s.id, { state: same ? { ...s, pages: t.state.pages } : s, picked: t.picked.filter((u) => alive.has(u)), view: { ...t.view, page } });
  if (moved && t.marks.length) void call<Tab["marks"]>("bookmarks", { doc: s.id }).then((marks) => patchTab(s.id, { marks })).catch(() => undefined);
}
/** Changes are sent one after the other; calls running at the same time could overtake each other. */
let queue: Promise<unknown> = Promise.resolve();
export function change<T = DocState>(cmd: string, args: Record<string, unknown>): Promise<T> {
  const send = () => {
    const r = queue.then(() => call<T>(cmd, args));
    queue = r.catch(() => undefined);
    return r;
  };
  // Words that are being typed in the page become an editing step of their own first.
  return cmd.startsWith("text_") ? send() : hooks.finishText().then(send);
}
/** Waits until nothing typed or changed is still on its way. */
export async function settle() {
  await hooks.finishText();
  await queue;
}
export async function edit(doc: number, op: Record<string, unknown>) {
  try {
    applyState(await change("edit", { doc, op }));
    return true;
  } catch (e) {
    fail(e);
    return false;
  }
}
export const undo = (doc: number, redo = false) => change("undo", { doc, redo }).then(applyState).catch(fail);

const saveTimers = new Map<number, number>();
export function setView(id: number, p: Partial<View>) {
  const t = tabOf(id);
  if (!t || Object.entries(p).every(([k, v]) => t.view[k as keyof View] === v)) return;
  patchTab(id, { view: { ...t.view, ...p } });
  clearTimeout(saveTimers.get(id));
  saveTimers.set(id, window.setTimeout(() => flushView(id), 600));
}
export function flushView(id: number) {
  clearTimeout(saveTimers.get(id));
  const t = tabOf(id);
  if (t) return call("save_reading", { doc: id, page: t.view.page, view: t.view }).catch(() => undefined);
}
let jumps = 1;
export function goTo(id: number, page: number, y?: number) {
  const t = tabOf(id);
  if (!t) return;
  page = Math.max(0, Math.min(page, t.state.pages.length - 1));
  patchTab(id, { jump: { page, y, n: jumps++ } });
  setView(id, { page, fy: 0 });
}
export const setFit = (id: number, fit: Fit) => setView(id, { fit });

export function saveTabs() {
  void call("set_setting", { key: "tabs", value: { paths: state.tabs.map((t) => t.path), active: activeTab()?.path ?? null } }).catch(() => undefined);
  void call("set_setting", { key: "closed", value: state.closed.slice(0, 20) }).catch(() => undefined);
}

/** Set by the save feature; returns false if the document is still unsaved. */
export const hooks: { save: (id: number, as?: boolean) => Promise<boolean>; print: (id: number) => void; busy: () => boolean; /** false if the open XFA form is not to be left */ leaveForm: () => Promise<boolean>; /** ends typing in the page and keeps the words */ finishText: () => Promise<void> } = { finishText: async () => undefined, save: async () => false, print: () => undefined, busy: () => false, leaveForm: async () => true };

export async function closeTab(id: number): Promise<boolean> {
  await settle();
  const t = tabOf(id);
  if (!t) return true;
  if (t.state.dirty) {
    set({ active: id });
    const a = await ask<"save" | "discard">("unsaved", { name: t.name });
    if (!a || (a === "save" && !(await hooks.save(id)))) return false;
  }
  await flushView(id);
  stopSearch(id);
  set((s) => {
    const i = s.tabs.findIndex((x) => x.id === id);
    const tabs = s.tabs.filter((x) => x.id !== id);
    const next = tabs[Math.min(i, tabs.length - 1)]?.id ?? null;
    return {
      tabs, active: s.active === id ? next : s.active, split: s.split === id || s.split === next ? null : s.split, libraryRev: s.libraryRev + 1,
      closed: [{ path: t.path, name: t.name }, ...s.closed.filter((c) => c.path !== t.path)].slice(0, 20), chrome: tabs.length ? s.chrome : "full",
    };
  });
  await call("close_document", { doc: id, discard: true }).catch(fail);
  saveTabs();
  return true;
}
export async function closeMany(ids: number[]) {
  for (const id of ids) if (!(await closeTab(id))) return false;
  return true;
}
export const reopenClosed = () => {
  const c = state.closed[0];
  if (c) void openFile(c.path);
};

// ---- search --------------------------------------------------------------------------------------------------
const running = new Map<number, string>();
export function stopSearch(doc: number) {
  const id = running.get(doc);
  if (id) void call("cancel", { ids: [id] });
  running.delete(doc);
}
export function search(doc: number, query: string, o: { matchCase: boolean; wholeWord: boolean }) {
  stopSearch(doc);
  const t = tabOf(doc);
  if (!t) return;
  if (!query.trim()) return patchTab(doc, { search: { query, ...o, hits: [], at: -1, searched: 0, total: 0, done: true, capped: false } });
  const id = newId("s");
  running.set(doc, id);
  const from = t.view.page;
  patchTab(doc, { search: { query, ...o, hits: [], at: -1, searched: 0, total: t.state.pages.length, done: false, capped: false } });
  const on = channel<SearchBatch>((b) => {
    if (running.get(doc) !== id) return;
    const s = tabOf(doc)?.search;
    if (!s) return;
    const hits = b.hits.length ? s.hits.concat(b.hits) : s.hits;
    let at = s.at;
    // Go to the first match from the current page on; wrap to the first once the search ends.
    if (at < 0) at = hits.findIndex((h) => h.page >= from);
    if (at < 0 && b.done && hits.length) at = 0;
    patchTab(doc, { search: { ...s, hits, at, searched: b.searched, total: b.total, done: b.done, capped: b.capped } });
    if (s.at < 0 && at >= 0) showHit(doc, at);
  });
  call("search_document", { doc, query, options: o, id, on }).catch(fail);
}
export function showHit(doc: number, at: number) {
  const s = tabOf(doc)?.search;
  if (!s?.hits.length) return;
  at = (at + s.hits.length) % s.hits.length;
  patchTab(doc, { search: { ...s, at } });
  const h = s.hits[at];
  const page = tabOf(doc)!.state.pages.findIndex((p) => p.uid === h.uid);
  if (page >= 0) patchTab(doc, { jump: { page, y: -h.start - 1, n: jumps++ } }); // negative y: scroll to that character
}
