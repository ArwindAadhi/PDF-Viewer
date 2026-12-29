import { Channel, invoke } from "@tauri-apps/api/core";
import { MAC } from "./platform";
import type { AppError } from "./types";

export const call = <T,>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);
export function channel<T>(on: (m: T) => void) {
  const c = new Channel<T>();
  c.onmessage = on;
  return c;
}
export const errorOf = (e: unknown): AppError =>
  e && typeof e === "object" && "message" in e ? { code: (e as AppError).code ?? "error", message: String((e as AppError).message) } : { code: "error", message: String(e) };

let n = 0;
export const newId = (p = "r") => `${p}${Date.now().toString(36)}${(n++).toString(36)}`;

/** Windows and Android give own address schemes a host name instead. */
export const ORIGIN = MAC ? "doc://localhost" : "http://doc.localhost";
export interface Picture { bitmap: ImageBitmap; complete: boolean; source: string }

/** Fetches one page picture. Aborting also stops the render in Rust. */
/** Not through `Response.blob()`: WebView2 keeps the data of every such blob until the app ends. */
async function decode(data: ArrayBuffer, type: string): Promise<ImageBitmap> {
  if (!("ImageDecoder" in window)) return createImageBitmap(new Blob([data], { type }));
  const d = new ImageDecoder({ data, type });
  try {
    const { image } = await d.decode();
    try {
      return await createImageBitmap(image);
    } finally {
      image.close();
    }
  } finally {
    d.close();
  }
}

export async function fetchPage(o: { doc: number; uid: number; w: number; h: number; prio: number; budget?: number; crop?: number[]; signal: AbortSignal }): Promise<Picture> {
  const id = newId();
  const stop = () => void call("cancel", { ids: [id] });
  o.signal.throwIfAborted();
  o.signal.addEventListener("abort", stop, { once: true });
  try {
    const q = `w=${o.w}&h=${o.h}&p=${o.prio}&id=${id}${o.budget ? `&b=${o.budget}` : ""}${o.crop ? `&c=${o.crop.map((v) => v.toFixed(2)).join(",")}` : ""}`;
    const r = await fetch(`${ORIGIN}/page/${o.doc}/${o.uid}?${q}`, { signal: o.signal });
    if (!r.ok) throw { code: r.status === 410 ? "cancelled" : "error", message: await r.text() };
    const bitmap = await decode(await r.arrayBuffer(), r.headers.get("content-type")!);
    return { bitmap, complete: r.headers.get("x-complete") === "1", source: r.headers.get("x-source") ?? "" };
  } finally {
    o.signal.removeEventListener("abort", stop);
  }
}
