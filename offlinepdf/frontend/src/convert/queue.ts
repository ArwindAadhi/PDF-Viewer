import { useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { call } from "../api";
import { fail, get, set as setApp } from "../store";

export interface Target { ext: string; how: "native" | "browser" | "office" | "ocr"; note: string }
export interface Format { kind: string; category: string; targets: Target[] }
export interface Language { id: string; engine: "windows" | "tesseract"; name: string; bytes: number | null }
export interface Info { languages: Language[]; tesseract: string | null; office: string | null; formats: Format[] }
export interface Source { path: string; name: string; size: number; kind: string; pages: number | null; locked: boolean; error: string | null; to: string; password: string }
export interface Job { id: number; name: string; sources: string[]; kind: string; target: string; status: "waiting" | "running" | "done" | "failed" | "cancelled"; code: string | null; message: string | null; done: number; total: number; outputs: string[]; ms: number }
export interface Options { quality: number; dpi: number; pages: string; maxSide: number; gray: boolean; paper: string; landscape: boolean; margin: number; look: boolean; ocr: boolean; ocrAll: boolean }

interface State { info: Info | null; sources: Source[]; jobs: Job[]; options: Options; folder: string | null; combine: boolean; reading: boolean }
/** Kept outside the screen, so it survives switching to a document and back. */
let state: State = { info: null, sources: [], jobs: [], options: { quality: 85, dpi: 150, pages: "", maxSide: 0, gray: false, paper: "auto", landscape: false, margin: 18, look: true, ocr: false, ocrAll: false }, folder: null, combine: false, reading: false };
const subs = new Set<() => void>();
export const now = () => state;
export function put(p: Partial<State>) {
  state = { ...state, ...p };
  subs.forEach((f) => f());
}
export const useQueue = () => useSyncExternalStore((f) => (subs.add(f), () => subs.delete(f)), now);

export const isBusy = () => state.jobs.some((j) => j.status === "waiting" || j.status === "running");
export const targetsOf = (kind: string) => state.info?.formats.find((f) => f.kind === kind)?.targets ?? [];
export const loadInfo = () => call<Info>("convert_info").then((info) => put({ info })).catch(fail);

const merge = (rows: Job[]) => {
  const m = new Map(state.jobs.map((j) => [j.id, j]));
  // An answer to a command can arrive after newer news about the same job.
  for (const r of rows) if (!(r.status === "waiting" && m.has(r.id))) m.set(r.id, r);
  put({ jobs: [...m.values()].sort((a, b) => a.id - b.id) });
};
void listen<Job>("conversion", (e) => {
  merge([e.payload]);
  if (e.payload.status === "done") setApp((s) => ({ libraryRev: s.libraryRev + 1 }));
});

/** The chosen language, else the interface's own, else the first one. */
export const language = () => {
  const v = state.info?.languages ?? [], mine = navigator.language.slice(0, 2);
  return (v.find((l) => l.id === get().ui.ocrLanguage) ?? v.find((l) => l.id.startsWith(`windows:${mine}`)) ?? v[0])?.id ?? "";
};
export const usesOcr = (s: { kind: string; to: string }) => targetsOf(s.kind).find((t) => t.ext === s.to)?.how === "ocr";
export async function addFiles(paths: string[], prefer?: string) {
  if (!state.info) await loadInfo();
  const fresh = paths.filter((p) => !state.sources.some((s) => s.path === p));
  if (!fresh.length) return;
  put({ reading: true });
  try {
    const got = await call<Omit<Source, "to" | "password">[]>("convert_probe", { paths: fresh });
    // Files of one kind usually go to one format, so the last choice for the kind is used again.
    const known = new Set(state.sources.map((s) => s.path));
    put({ sources: [...state.sources, ...got.filter((s) => !known.has(s.path)).map((s) => {
      const t = targetsOf(s.kind), same = state.sources.find((o) => o.kind === s.kind)?.to;
      return { ...s, error: s.error ?? (t.length ? null : `${s.kind.toUpperCase()} files need LibreOffice, which was not found on this computer.`), to: (t.some((x) => x.ext === prefer) ? prefer : same) ?? t[0]?.ext ?? "", password: "" };
    })] });
  } catch (e) {
    fail(e);
  } finally {
    put({ reading: false });
  }
}
export async function start() {
  const good = state.sources.filter((s) => !s.error && s.to);
  try {
    const rows = await call<Job[]>("convert_start", { items: good.map((s) => ({ path: s.path, to: s.to, password: s.password || null })), settings: { ...state.options, language: language() }, folder: state.folder, combine: state.combine && canCombine(good) });
    put({ sources: state.sources.filter((s) => s.error) });
    merge(rows);
  } catch (e) {
    fail(e);
  }
}
export const canCombine = (v: Source[]) => v.length > 1 && v.every((s) => state.info?.formats.find((f) => f.kind === s.kind)?.category === "image" && s.to === "pdf");
export const cancel = (ids: number[]) => call("convert_cancel", { ids }).catch(fail);
export async function retry(id: number, password?: string) {
  try {
    const rows = await call<Job[]>("convert_retry", { id, password: password ?? null });
    put({ jobs: state.jobs.filter((j) => j.id !== id) });
    merge(rows);
  } catch (e) {
    fail(e);
  }
}
export const clearDone = () => call("convert_clear").then(() => put({ jobs: state.jobs.filter((j) => j.status === "waiting" || j.status === "running") })).catch(fail);
