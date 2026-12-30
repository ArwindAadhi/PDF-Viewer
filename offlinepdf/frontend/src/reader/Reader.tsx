import { useEffect, useRef, useState } from "react";
import { ALargeSmall, ChevronDown, ChevronUp, Copy, Highlighter, WholeWord, X } from "lucide-react";
import { call } from "../api";
import { fail, openFile, patchTab, search, set, setUi, showHit, tabOf, toast, useStore, closeTab, flushView } from "../store";
import type { Tab } from "../types";
import { Btn } from "../ui/bits";
import { WINDOWS } from "../platform";
import { present } from "../commands";
import { copySelection } from "./actions";
import { AnnotBar } from "./AnnotBar";
import { markSelection, MARKUP } from "./annots";
import { SidePanel } from "./SidePanel";
import { TextBar } from "./TextLayer";
import { Toolbar } from "./Toolbar";
import { Viewport } from "./Viewport";

function FindBar({ tab }: { tab: Tab }) {
  const s = tab.search;
  const [q, setQ] = useState(s?.query ?? "");
  const [o, setO] = useState({ matchCase: s?.matchCase ?? false, wholeWord: s?.wholeWord ?? false });
  const first = useRef(true);
  useEffect(() => document.querySelector<HTMLInputElement>("#find")?.select(), []);
  useEffect(() => {
    if (first.current && s && s.query === q) return void (first.current = false);
    first.current = false;
    const t = setTimeout(() => search(tab.id, q, o), 180);
    return () => clearTimeout(t);
  }, [q, o]);
  const n = s?.hits.length ?? 0;
  return (
    <div className="findbar" role="search">
      <input id="find" type="text" placeholder="Find in document" aria-label="Find in document" value={q} spellCheck={false} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => {
        if (e.key === "Enter") (e.preventDefault(), s && showHit(tab.id, s.at + (e.shiftKey ? -1 : 1)));
      }} />
      <span className="count" role="status">{!q.trim() ? "" : n ? `${Math.max(0, s!.at) + 1} of ${n}${s!.capped || !s!.done ? "+" : ""}` : s?.done ? "No matches" : "Searching…"}</span>
      <Btn icon={<ALargeSmall size={16} />} tip="Match case" on={o.matchCase} onClick={() => setO({ ...o, matchCase: !o.matchCase })} />
      <Btn icon={<WholeWord size={16} />} tip="Whole words" on={o.wholeWord} onClick={() => setO({ ...o, wholeWord: !o.wholeWord })} />
      <Btn icon={<ChevronUp size={16} />} tip="Previous match (Shift+F3)" disabled={!n} onClick={() => showHit(tab.id, s!.at - 1)} />
      <Btn icon={<ChevronDown size={16} />} tip="Next match (F3)" disabled={!n} onClick={() => showHit(tab.id, s!.at + 1)} />
      <Btn label="List" tip="Show all matches in the side panel" disabled={!n} onClick={() => setUi({ panel: true, panelTab: "search" })} />
      <Btn icon={<X size={16} />} tip="Close (Esc)" onClick={() => (set({ searchOpen: false }), patchTab(tab.id, { search: null }))} />
    </div>
  );
}

function DiskNotice({ tab }: { tab: Tab }) {
  if (tab.disk === "ok") return null;
  const reload = async () => {
    const { id, path, state } = tab;
    if (state.dirty) return toast("Save your edits as a new file first; reloading would lose them.", true);
    await flushView(id);
    await call("close_document", { doc: id, discard: true }).catch(fail);
    set((s) => ({ tabs: s.tabs.filter((t) => t.id !== id) }));
    await openFile(path);
  };
  return (
    <div className="notice" role="alert">
      {tab.disk === "missing" ? "This file was moved, renamed or deleted. You can keep reading and save a copy." : "This file was changed by another program."}
      {tab.disk === "changed" && <Btn label="Reload" onClick={reload} />}
      {tab.disk === "missing" && <Btn label="Close" onClick={() => closeTab(tab.id)} />}
    </div>
  );
}

export function Reader({ tab }: { tab: Tab }) {
  const { chrome, annotBar, searchOpen, split, active } = useStore((s) => s), panel = useStore((s) => s.ui.panel);
  const other = split !== null && split !== active ? tabOf(split) : null;
  const full = chrome === "full";
  const tool = useStore((s) => s.tool);
  // With a markup tool chosen, releasing a text selection marks it.
  const up = () => MARKUP.includes(tool) && setTimeout(() => tabOf(tab.id)?.sel && markSelection(tab.id, tool as "highlight").then(() => patchTab(tab.id, { sel: null })), 40);
  return (
    <div className={`reader ${chrome}`}>
      {full && <Toolbar tab={tab} />}
      {full && annotBar && tool !== "edittext" && <AnnotBar tab={tab} />}
      {full && tool === "edittext" && <TextBar key={tab.id} tab={tab} />}
      <DiskNotice tab={tab} />
      {full && WINDOWS && tab.form === 2 && <div className="notice" role="note"><span className="grow">This is an XFA form. Its fields are shown in a view of their own.</span><Btn small label="Fill in the form…" onClick={() => set({ xfa: tab.id })} /></div>}
      <div className="body">
        {full && panel && <SidePanel key={tab.id} tab={tab} />}
        <div className="stage" onPointerUp={up}>
          <Viewport key={tab.id} tab={tab} active />
          {searchOpen && chrome !== "present" && <FindBar key={tab.id} tab={tab} />}
          {tab.sel && tool === "select" && full && (
            <div className="selactions"><Btn icon={<Copy size={15} />} label="Copy" onClick={() => copySelection(tab.id)} /><Btn icon={<Highlighter size={15} />} label="Highlight" onClick={() => markSelection(tab.id, "highlight").then(() => patchTab(tab.id, { sel: null }))} /></div>
          )}
          {!full && <button className="exit" onClick={() => (chrome === "present" ? present(false) : set({ chrome: "full" }))}>{chrome === "present" ? "End presentation" : "Leave reading mode"}{WINDOWS ? " (Esc)" : ""}</button>}
        </div>
        {full && other && (
          <div className="stage second">
            <div className="splithead"><span>{other.name}</span><Btn small label="Switch sides" onClick={() => set({ active: other.id, split: tab.id })} /><Btn small icon={<X size={14} />} tip="Close split view" onClick={() => set({ split: null })} /></div>
            <Viewport key={other.id} tab={other} active={false} />
          </div>
        )}
      </div>
      {full && <Status tab={tab} />}
    </div>
  );
}
function Status({ tab }: { tab: Tab }) {
  const p = tab.state.pages[tab.view.page];
  const mm = (v: number) => Math.round((v / 72) * 25.4);
  return (
    <footer className="status"><span>Page {tab.view.page + 1} of {tab.state.pages.length}</span><span>{p && `${mm(p.w)} × ${mm(p.h)} mm`}</span>{tab.encrypted && <span>Password protected</span>}{tab.picked.length > 0 && <span>{tab.picked.length} pages selected</span>}<span className="grow" />{tab.state.dirty && <span>Unsaved edits</span>}</footer>
  );
}
