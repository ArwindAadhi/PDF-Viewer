import { useEffect, useState } from "react";
import { ArrowLeftToLine, ArrowRightToLine, Bookmark, BookmarkCheck, BookOpen, ChevronDown, ChevronLeft, ChevronRight, Columns2, Hand, Maximize, Minus, MoreHorizontal, MousePointer2, PanelLeft, Pencil, Plus, Presentation, Printer, Redo2, Save, Search, TextCursorInput, Undo2 } from "lucide-react";
import { present, setFullscreen, toggleBookmark } from "../commands";
import { ask, get, goTo, hooks, set, setFit, setUi, setView, settle, undo, useStore } from "../store";
import type { Tab } from "../types";
import { Btn, Item, Menu } from "../ui/bits";
import { viewports } from "./Viewport";
import { PHONE } from "../platform";
import { menuExtras } from "./extras";

const ZOOMS = [0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4, 8];

function PageBox({ tab }: { tab: Tab }) {
  const n = tab.view.page + 1, count = tab.state.pages.length;
  const [v, setV] = useState<string | null>(null);
  useEffect(() => setV(null), [n]);
  const go = () => {
    const x = parseInt(v ?? "", 10);
    if (x >= 1 && x <= count) goTo(tab.id, x - 1);
    setV(null);
  };
  return (
    <span className="pagebox">
      <input id="page-box" aria-label="Page number" inputMode="numeric" value={v ?? n} size={String(count).length} onFocus={(e) => e.target.select()} onChange={(e) => setV(e.target.value.replace(/\D/g, ""))}
        onKeyDown={(e) => {
          if (e.key === "Enter") (go(), e.currentTarget.blur());
          if (e.key === "Escape") (setV(null), e.currentTarget.blur());
        }} onBlur={() => setV(null)} />
      <span>of {count}</span>
    </span>
  );
}

export function Toolbar({ tab }: { tab: Tab }) {
  const ui = useStore((s) => s.ui), tool = useStore((s) => s.tool), annotBar = useStore((s) => s.annotBar), split = useStore((s) => s.split), tabs = useStore((s) => s.tabs), sync = useStore((s) => s.syncScroll), searchOpen = useStore((s) => s.searchOpen);
  const { view, id } = tab, last = tab.state.pages.length - 1;
  const [, redraw] = useState(0);
  // The zoom label depends on the laid-out scale, known after the viewport has measured itself.
  useEffect(() => {
    const f = requestAnimationFrame(() => redraw((x) => x + 1));
    return () => cancelAnimationFrame(f);
  }, [view.zoom, view.fit, view.page, view.spread, ui.panel, split]);
  const zoom = viewports.get(id)?.scale() ?? view.zoom;
  const marked = tab.marks.some((m) => m.page === view.page);
  return (
    <div className="toolbar" role="toolbar" aria-label="Document tools">
      <Btn icon={<PanelLeft size={18} />} tip="Side panel (F4)" on={ui.panel} onClick={() => setUi({ panel: !ui.panel })} />
      <span className="sep" />
      {!PHONE && <><Btn icon={<ArrowLeftToLine size={16} />} tip="First page (Home)" disabled={view.page === 0} onClick={() => goTo(id, 0)} />
      <Btn icon={<ChevronLeft size={18} />} tip="Previous page (Left)" disabled={view.page === 0} onClick={() => viewports.get(id)?.step(-1)} /></>}
      <PageBox tab={tab} />
      {!PHONE && <>      <Btn icon={<ChevronRight size={18} />} tip="Next page (Right)" disabled={view.page === last} onClick={() => viewports.get(id)?.step(1)} />
      <Btn icon={<ArrowRightToLine size={16} />} tip="Last page (End)" disabled={view.page === last} onClick={() => goTo(id, last)} /></>}
      <span className="sep" />
      {!PHONE && <Btn icon={<Minus size={16} />} tip="Zoom out (Ctrl+-)" onClick={() => viewports.get(id)?.zoomBy(1 / 1.2)} />}
      {!PHONE && <><Menu tip="Zoom" button={<><span className="zoom">{Math.round(zoom * 100)}%</span><ChevronDown size={13} /></>}>
        <Item on={view.fit === "width"} keys="Ctrl+0" onClick={() => setFit(id, "width")}>Fit width</Item>
        <Item on={view.fit === "page"} keys="Ctrl+1" onClick={() => setFit(id, "page")}>Fit page</Item>
        <hr />
        {ZOOMS.map((z) => <Item key={z} on={view.fit === "none" && Math.abs(zoom - z) < 0.005} keys={z === 1 ? "Ctrl+2" : undefined} onClick={() => viewports.get(id)?.zoomTo(z)}>{z * 100}%</Item>)}
        <hr />
        <Item onClick={async () => { const v = await ask<string>("prompt", { title: "Custom zoom", label: "Zoom in percent (10 to 1600)", value: String(Math.round(zoom * 100)), yes: "Zoom" }); const n = parseFloat(v ?? ""); if (n >= 10 && n <= 1600) viewports.get(id)?.zoomTo(n / 100); }}>Custom…</Item>
      </Menu>
      <Btn icon={<Plus size={16} />} tip="Zoom in (Ctrl++)" onClick={() => viewports.get(id)?.zoomBy(1.2)} />
      <Menu tip="Page layout" button={<><BookOpen size={17} /><ChevronDown size={13} /></>}>
        <Item on={!view.spread} onClick={() => setView(id, { spread: false })}>One page</Item>
        <Item on={view.spread} onClick={() => setView(id, { spread: true })}>Two pages side by side</Item>
        {view.spread && <Item on={view.cover} onClick={() => setView(id, { cover: !view.cover })}>First page is a cover</Item>}
        <hr />
        <Item on={view.continuous} onClick={() => setView(id, { continuous: true })}>Continuous scrolling</Item>
        <Item on={!view.continuous} onClick={() => setView(id, { continuous: false })}>One screen at a time</Item>
        <hr />
        {(["normal", "sepia", "dark"] as const).map((p) => <Item key={p} on={ui.paper === p} onClick={() => setUi({ paper: p })}>{{ normal: "White paper", sepia: "Sepia paper", dark: "Dark paper" }[p]}</Item>)}
      </Menu></>}
      <span className="grow" />
      {!PHONE && <><Btn icon={<MousePointer2 size={16} />} tip="Select text (V)" on={tool === "select"} onClick={() => set({ tool: "select" })} />
        <Btn icon={<Hand size={16} />} tip="Hand (H)" on={tool === "hand"} onClick={() => set({ tool: "hand" })} /></>}
      <Btn icon={<Pencil size={16} />} label="Annotate" on={annotBar} onClick={() => set({ annotBar: !annotBar, tool: "select", selected: null })} />
      {!PHONE && <Btn icon={<TextCursorInput size={17} />} label="Edit text" tip="Change text that is already in the PDF (X)" on={tool === "edittext"} onClick={() => set({ tool: tool === "edittext" ? "select" : "edittext", annotBar: false, selected: null })} />}
      <span className="sep" />
      <Btn icon={<Undo2 size={17} />} tip="Undo (Ctrl+Z)" disabled={!tab.state.canUndo} onClick={() => undo(id)} />
      {!PHONE && <Btn icon={<Redo2 size={17} />} tip="Redo (Ctrl+Y)" disabled={!tab.state.canRedo} onClick={() => undo(id, true)} />}
      {menuExtras.canSave && <Btn icon={<Save size={17} />} tip="Save (Ctrl+S)" disabled={!tab.state.dirty} onClick={() => hooks.save(id)} />}
      {!PHONE && <Btn icon={<Printer size={17} />} tip="Print (Ctrl+P)" onClick={() => settle().then(() => hooks.print(id))} />}
      <span className="sep" />
      {!PHONE && <Btn icon={marked ? <BookmarkCheck size={17} /> : <Bookmark size={17} />} tip={marked ? "Remove bookmark (Ctrl+B)" : "Bookmark this page (Ctrl+B)"} on={marked} onClick={toggleBookmark} />}
      <Btn icon={<Search size={17} />} tip="Find (Ctrl+F)" on={searchOpen} onClick={() => set({ searchOpen: !searchOpen })} />
      <Menu tip="More" align="right" button={<MoreHorizontal size={18} />}>
        {PHONE && <>
          {tab.state.canRedo && <Item onClick={() => undo(id, true)}><Redo2 size={15} /> Redo</Item>}
          <Item onClick={toggleBookmark}><Bookmark size={15} /> {marked ? "Remove bookmark" : "Bookmark this page"}</Item>
          <Item onClick={() => setFit(id, "width")}><Maximize size={15} /> Fit width</Item>
          <Item onClick={() => setView(id, { continuous: !view.continuous })}><Columns2 size={15} /> {view.continuous ? "One page at a time" : "Continuous scrolling"}</Item>
          <Item onClick={() => setUi({ paper: ui.paper === "dark" ? "normal" : "dark" })}><BookOpen size={15} /> {ui.paper === "dark" ? "White paper" : "Dark paper"}</Item>
        </>}
        <Item keys="Ctrl+H" onClick={() => set({ chrome: "reading" })}><BookOpen size={15} /> Reading mode</Item>
        {!PHONE && <><Item keys="F11" onClick={() => setFullscreen(true)}><Maximize size={15} /> Full screen</Item>
          <Item keys="F5" onClick={() => present(true)}><Presentation size={15} /> Present</Item></>}
        {tabs.length > 1 && !PHONE && <hr />}
        {PHONE ? null : split === null ? tabs.filter((t) => t.id !== id).slice(0, 8).map((t) => <Item key={t.id} onClick={() => set({ split: t.id })}><Columns2 size={15} /> Compare with {t.name}</Item>) : <>
          <Item on={sync} onClick={() => set({ syncScroll: !get().syncScroll })}>Turn pages together</Item>
          <Item onClick={() => set({ split: null })}>Close split view</Item>
        </>}
        <hr />
        {menuExtras.items(tab).map((x) => (x ? <Item key={x.label} keys={x.keys} onClick={x.run}>{x.label}</Item> : null))}
        <Item onClick={() => ask("info", { doc: id })}>Document properties</Item>
      </Menu>
    </div>
  );
}
