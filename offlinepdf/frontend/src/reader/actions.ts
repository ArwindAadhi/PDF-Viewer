import { call } from "../api";
import { confirm, fail, patchTab, tabOf, toast } from "../store";
import { texts } from "./cache";

export async function followLink(uri: string) {
  if (!/^(https?:|mailto:)/i.test(uri)) return toast("This link type is blocked for your safety: " + uri.slice(0, 80), true);
  if (await confirm("Open this link?", uri, "Open in browser")) call("open_link", { url: uri }).catch(fail);
}

export async function selectedText(doc: number): Promise<string> {
  const t = tabOf(doc);
  if (!t?.sel) return "";
  let { a, b } = t.sel;
  if (b[0] < a[0] || (b[0] === a[0] && b[1] < a[1])) [a, b] = [b, a];
  const out: string[] = [];
  for (let i = a[0]; i <= b[0]; i++) {
    const p = t.state.pages[i];
    if (!p || p.blank) continue;
    const chars = [...(await texts.get(doc, p.uid, p.key)).text];
    out.push(chars.slice(i === a[0] ? a[1] : 0, i === b[0] ? b[1] : undefined).join(""));
  }
  return out.join("\n");
}
export async function copySelection(doc: number) {
  try {
    const s = await selectedText(doc);
    if (!s) return;
    await navigator.clipboard.writeText(s.replace(/\n/g, "\r\n"));
    toast("Copied");
  } catch (e) {
    fail(e);
  }
}
export function selectAll(doc: number) {
  const t = tabOf(doc);
  if (t) patchTab(doc, { sel: { a: [0, 0], b: [t.state.pages.length - 1, Infinity] } });
}
