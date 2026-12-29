import { open, save } from "@tauri-apps/plugin-dialog";
import { call } from "./api";
import { PHONE } from "./platform";
import { ask, toast } from "./store";

interface Filter { name: string; extensions: string[] }
interface Options { title?: string; filters?: Filter[]; defaultPath?: string; multiple?: boolean; directory?: boolean }
interface Brought { paths: string[]; problem: string }

const IMAGES = ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"];
const typesOf = (f: Filter[] = []) => {
  const all = f.flatMap((x) => x.extensions);
  return all.length && all.every((x) => x === "pdf") ? ["application/pdf"] : all.length && all.every((x) => IMAGES.includes(x)) ? ["image/*"] : ["*/*"];
};
const taken = ({ paths, problem }: Brought) => (problem && toast(problem, true), paths);

/**
 * Chooses files. On a phone the system's picker hands over copies in the app's own folder, so the originals cannot be
 * changed; there a folder is always that folder.
 */
export async function pick(o: Options): Promise<string | string[] | null> {
  if (!PHONE) return open(o);
  if (o.directory) return call<string>("phone_folder");
  const paths = taken(await call<Brought>("phone_pick", { multiple: !!o.multiple, types: typesOf(o.filters) }));
  return paths.length ? (o.multiple ? paths : paths[0]) : null;
}
/** Chooses where a new file goes. On a phone it gets a free name in the app's folder; "Save to phone" takes it further. */
export async function pickSave(o: Options): Promise<string | null> {
  if (!PHONE) return save(o);
  const given = (o.defaultPath ?? "Document").split(/[\\/]/).pop()!, dot = given.lastIndexOf("."), ext = dot > 0 ? given.slice(dot) : "";
  const name = await ask<string>("prompt", { title: o.title ?? "Save", label: "Name", value: ext ? given.slice(0, dot) : given, yes: "Save" });
  if (!name?.trim()) return null;
  return call<string>("phone_free", { name: name.trim().toLowerCase().endsWith(ext.toLowerCase()) && ext ? name.trim() : name.trim() + ext });
}
/** Files that other apps asked to open. */
export const incoming = async () => (PHONE ? taken(await call<Brought>("phone_incoming")) : []);
