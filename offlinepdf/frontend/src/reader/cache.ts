import { call } from "../api";
import type { PageMeta, PageText } from "../types";

/** Page details that only change with the page's `key`. */
class Lookup<T> {
  private map = new Map<string, Promise<T>>();
  constructor(private cmd: string, private limit: number) {}
  get(doc: number, uid: number, key: string): Promise<T> {
    const k = `${doc}/${uid}/${key}`;
    let v = this.map.get(k);
    if (v) this.map.delete(k);
    else {
      v = call<T>(this.cmd, { doc, uid });
      v.catch(() => this.map.delete(k));
    }
    this.map.set(k, v);
    if (this.map.size > this.limit) this.map.delete(this.map.keys().next().value!);
    return v;
  }
}
export const metas = new Lookup<PageMeta>("page_meta", 300);
export const texts = new Lookup<PageText>("page_text", 60);
