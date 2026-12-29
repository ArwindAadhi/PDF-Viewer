import { ChevronDown, Copy, RotateCcw, RotateCw, Trash2 } from "lucide-react";
import { pick } from "../files";
import { errorOf } from "../api";
import { applyState, ask, change, edit, fail, patchTab } from "../store";
import type { Decor, Tab } from "../types";
import { Btn, Item, Menu } from "../ui/bits";
import { menuExtras } from "./extras";

/** Page numbers such as "2-4, 9" to page ids. */
export function parsePages(s: string, tab: Tab): number[] | null {
  const n = tab.state.pages.length, out = new Set<number>();
  for (const part of s.split(",").map((x) => x.trim()).filter(Boolean)) {
    const m = /^(\d*)\s*(-?)\s*(\d*)$/.exec(part);
    if (!m) return null;
    const a = m[1] ? +m[1] : 1, b = m[2] ? (m[3] ? +m[3] : n) : a;
    if (a < 1 || b > n || a > b) return null;
    for (let i = a; i <= b; i++) out.add(tab.state.pages[i - 1].uid);
  }
  return out.size ? [...out] : null;
}

export function PageTools({ tab }: { tab: Tab }) {
  const picked = tab.picked.length ? tab.picked : [tab.state.pages[tab.view.page]?.uid];
  const at = Math.max(...picked.map((u) => tab.state.pages.findIndex((p) => p.uid === u))) + 1;
  const what = picked.length > 1 ? `${picked.length} pages` : "this page";
  const insert = async () => {
    const path = await pick({ title: "Insert pages from a PDF", filters: [{ name: "PDF documents", extensions: ["pdf"] }] });
    if (typeof path !== "string") return;
    const range = await ask<string>("prompt", { title: "Insert pages", label: "Pages to insert, such as 1-3, 7. Leave empty for all.", value: "", yes: "Insert", optional: true });
    if (range === null) return;
    let password: string | null = null;
    for (;;) {
      try {
        return applyState(await change("insert_pdf", { doc: tab.id, at, path, password, range }));
      } catch (e) {
        if (errorOf(e).code !== "password") return fail(e);
        const next: string | null = await ask<string>("password", { name: path.split(/[\\/]/).pop(), wrong: password !== null });
        if (next === null) return;
        password = next;
      }
    }
  };
  return (
    <div className="panelbar pagetools">
      <Btn small icon={<RotateCcw size={15} />} tip={`Rotate ${what} left (Ctrl+Shift+R)`} onClick={() => edit(tab.id, { op: "rotate", pages: picked, by: -1 })} />
      <Btn small icon={<RotateCw size={15} />} tip={`Rotate ${what} right (Ctrl+R)`} onClick={() => edit(tab.id, { op: "rotate", pages: picked, by: 1 })} />
      <Btn small icon={<Copy size={15} />} tip={`Duplicate ${what}`} onClick={() => edit(tab.id, { op: "duplicate", pages: picked })} />
      <Btn small icon={<Trash2 size={15} />} tip={`Delete ${what}`} disabled={picked.length >= tab.state.pages.length} onClick={() => edit(tab.id, { op: "delete", pages: picked })} />
      <span className="grow" />
      <Menu tip="Page tools" align="right" button={<>Pages<ChevronDown size={13} /></>}>
        <Item onClick={async () => {
          const s = await ask<string>("prompt", { title: "Select pages", label: `Page numbers, such as 2-4, 9 (1 to ${tab.state.pages.length})`, value: "", yes: "Select" });
          if (s === null) return;
          const p = parsePages(s, tab);
          if (p) patchTab(tab.id, { picked: p }); else fail(`"${s}" is not a list of pages in this document.`);
        }}>Select by number…</Item>
        <Item onClick={() => patchTab(tab.id, { picked: tab.state.pages.map((p) => p.uid) })}>Select all pages</Item>
        <Item onClick={() => patchTab(tab.id, { picked: tab.state.pages.filter((_, i) => i % 2 === 0).map((p) => p.uid) })}>Select odd pages</Item>
        <Item onClick={() => patchTab(tab.id, { picked: tab.state.pages.filter((_, i) => i % 2).map((p) => p.uid) })}>Select even pages</Item>
        <Item onClick={async () => {
          const n = tab.state.pages.length, s = await ask<string>("prompt", { title: `Move ${what}`, label: `Behind which page? 0 is the beginning, ${n} the end.`, value: "", yes: "Move" });
          if (s === null) return;
          if (/^\d+$/.test(s.trim()) && +s <= n) void edit(tab.id, { op: "move", pages: picked, to: +s }); else fail(`Enter a number from 0 to ${n}.`);
        }}>Move {what}…</Item>
        <hr />
        <Item onClick={() => { const p = tab.state.pages[Math.max(0, at - 1)]; void edit(tab.id, { op: "insertBlank", at, size: [p.w, p.h] }); }}>Insert blank page after</Item>
        <Item onClick={insert}>Insert pages from a PDF…</Item>
        <Item onClick={async () => {
          const m = await ask<{ margins: number[] | null; all: boolean }>("crop", { tab: tab.id, uid: picked[0], what });
          if (m) change("crop_margins", { doc: tab.id, pages: m.all ? tab.state.pages.map((p) => p.uid) : picked, margins: m.margins }).then(applyState).catch(fail);
        }}>Crop {what}…</Item>
        <Item onClick={async () => {
          const d = await ask<{ decor: Decor | null }>("decor", { decor: tab.state.decor });
          if (d) void edit(tab.id, { op: "setDecor", decor: d.decor });
        }}>Header, footer, watermark…</Item>
        {menuExtras.canSave && <><hr />
          <Item onClick={() => menuPages.extract?.(tab, picked)}>Extract {what}…</Item>
          <Item onClick={() => menuPages.split?.(tab)}>Split document…</Item></>}
      </Menu>
    </div>
  );
}
export const menuPages: { extract?: (t: Tab, uids: number[]) => void; split?: (t: Tab) => void } = {};
