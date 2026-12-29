import { XfaView } from "./reader/XfaView";
import { Component, useEffect, type ReactNode } from "react";
import { Clock, FileText, FolderOpen, Home as HomeIcon, Plus, Settings as Cog, Star, Tags, Wand2, X } from "lucide-react";
import { onKey, openDialog } from "./commands";
import { Dialogs } from "./ui/Dialogs";
import { Home } from "./home/Home";
import { Library } from "./home/Library";
import { Settings } from "./home/Settings";
import { Reader } from "./reader/Reader";
import { closeMany, closeTab, dismiss, get, reopenClosed, saveTabs, set, tabOf, useStore, type Screen } from "./store";
import { call } from "./api";
import { features } from "./features";
import { PHONE, SHOW_FILE } from "./platform";

class Guard extends Component<{ children: ReactNode }, { e: Error | null }> {
  state = { e: null as Error | null };
  static getDerivedStateFromError(e: Error) { return { e }; }
  render() {
    if (!this.state.e) return this.props.children;
    return <div className="empty big"><h2>Something went wrong on this screen</h2><p>{this.state.e.message}</p><p>Your unsaved edits are kept and can be restored.</p><button className="btn primary" onClick={() => this.setState({ e: null })}>Try again</button></div>;
  }
}

function TabStrip() {
  const { tabs, active } = useStore((s) => s);
  const grab = (e: React.PointerEvent, id: number) => {
    if (e.button !== 0 || (e.target as Element).closest(".x")) return;
    const x0 = e.clientX;
    let moved = false;
    const move = (m: PointerEvent) => {
      if (!moved && Math.abs(m.clientX - x0) < 10) return;
      moved = true;
      const over = document.elementFromPoint(m.clientX, m.clientY)?.closest<HTMLElement>("[data-tab]");
      const to = Number(over?.dataset.tab);
      if (!over || to === id) return;
      const list = [...get().tabs], i = list.findIndex((t) => t.id === id), j = list.findIndex((t) => t.id === to);
      const b = over.getBoundingClientRect();
      if ((j > i && m.clientX < b.left + b.width / 2) || (j < i && m.clientX > b.left + b.width / 2)) return;
      list.splice(j, 0, ...list.splice(i, 1));
      set({ tabs: list });
    };
    const up = () => (window.removeEventListener("pointermove", move), window.removeEventListener("pointerup", up), moved && saveTabs());
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };
  const menu = (e: React.MouseEvent, id: number) => {
    e.preventDefault();
    set((s) => ({ dialogs: [...s.dialogs, { id: -2, kind: "tabmenu", props: { id, x: e.clientX, y: e.clientY }, done: () => set((y) => ({ dialogs: y.dialogs.filter((d) => d.id !== -2) })) }] }));
  };
  return (
    <div className="tabs" role="tablist" aria-label="Open documents" onKeyDown={(e) => {
      const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
      if (d) (e.stopPropagation(), ((d > 0 ? document.activeElement?.nextElementSibling : document.activeElement?.previousElementSibling) as HTMLElement)?.focus());
    }}>
      <button role="tab" aria-selected={active === null} className={`tab home ${active === null ? "on" : ""}`} onClick={() => set({ active: null, libraryRev: get().libraryRev + 1 })} title="Library"><HomeIcon size={16} /> Library</button>
      {tabs.map((t) => (
        <div key={t.id} role="tab" tabIndex={0} aria-selected={t.id === active} data-tab={t.id} className={`tab ${t.id === active ? "on" : ""}`} title={t.path} onPointerDown={(e) => grab(e, t.id)} onClick={() => set({ active: t.id, selected: null })}
          onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && set({ active: t.id })} onAuxClick={(e) => e.button === 1 && closeTab(t.id)} onContextMenu={(e) => menu(e, t.id)}>
          <span className="name">{t.name}</span>{t.state.dirty && <span className="dirty" aria-label="Unsaved edits" />}
          <button className="x" tabIndex={-1} aria-label={`Close ${t.name}`} title="Close (Ctrl+W)" onClick={(e) => (e.stopPropagation(), closeTab(t.id))}><X size={13} /></button>
        </div>
      ))}
      <button className="tab add" title="Open a PDF (Ctrl+O)" aria-label="Open a PDF" onClick={openDialog}><Plus size={16} /></button>
    </div>
  );
}
export const tabMenu = (id: number) => [
  { label: "Close", run: () => closeTab(id) },
  { label: "Close others", run: () => closeMany(get().tabs.filter((t) => t.id !== id).map((t) => t.id)) },
  { label: "Close all", run: () => closeMany(get().tabs.map((t) => t.id)) },
  { label: "Reopen closed tab", off: !get().closed.length, run: reopenClosed },
  { label: "Compare side by side", off: get().active === id || get().active === null, run: () => set({ split: id }) },
  ...(PHONE ? [] : [
    { label: SHOW_FILE, run: () => call("reveal", { path: tabOf(id)!.path }) },
    { label: "Copy file path", run: () => navigator.clipboard.writeText(tabOf(id)!.path) },
  ]),
];

const NAV: [Screen, string, ReactNode][] = [
  ["home", "Home", <HomeIcon size={17} />], ["recent", "Recent", <Clock size={17} />], ["all", "All documents", <FileText size={17} />], ["favorites", "Favorites", <Star size={17} />],
  ["collections", "Collections", <Tags size={17} />], ["convert", "Conversion Studio", <Wand2 size={17} />], ["settings", "Settings", <Cog size={17} />],
];
function Main() {
  const screen = useStore((s) => s.screen);
  return (
    <div className="main">
      <nav aria-label="Main">
        <button className="btn primary wide" onClick={openDialog}><FolderOpen size={16} /><span>Open PDF</span></button>
        {NAV.filter((n) => (n[0] !== "convert" || features.Convert) && !(PHONE && n[0] === "recent")).map(([k, name, icon]) => <button key={k} className={`nav ${screen === k ? "on" : ""}`} aria-current={screen === k ? "page" : undefined} onClick={() => set({ screen: k })}>{icon}{PHONE && k === "all" ? "Documents" : name}</button>)}
      </nav>
      <main>
        <Guard key={screen}>
          {screen === "home" ? <Home /> : screen === "settings" ? <Settings /> : screen === "convert" && features.Convert ? <features.Convert /> : <Library key={screen} mode={screen} />}
        </Guard>
      </main>
    </div>
  );
}

export function App() {
  const { ready, active, chrome, tabs, toasts, ui, blocking, xfa } = useStore((s) => s), form = tabs.find((t) => t.id === xfa);
  const tab = tabs.find((t) => t.id === active);
  useEffect(() => {
    window.addEventListener("keydown", onKey);
    const noMenu = (e: Event) => !(e.target as Element).closest("input, textarea") && e.preventDefault();
    window.addEventListener("contextmenu", noMenu);
    return () => (window.removeEventListener("keydown", onKey), window.removeEventListener("contextmenu", noMenu));
  }, []);
  useEffect(() => {
    const dark = matchMedia("(prefers-color-scheme: dark)");
    const apply = () => (document.documentElement.dataset.theme = ui.theme === "system" ? (dark.matches ? "dark" : "light") : ui.theme);
    apply();
    document.documentElement.dataset.paper = ui.paper;
    dark.addEventListener("change", apply);
    return () => dark.removeEventListener("change", apply);
  }, [ui.theme, ui.paper]);
  useEffect(() => void (document.title = tab ? `${tab.name} - OfflinePDF` : "OfflinePDF"), [tab?.name]);
  return (
    <div className={`app ${chrome}`}>
      {chrome === "full" && <TabStrip />}
      {!ready ? <div className="grow" /> : tab ? <Guard key={tab.id}><Reader tab={tab} /></Guard> : <Main />}
      <div className="toasts" role="status" aria-live="polite">
        {toasts.map((t) => <div key={t.id} className={`toast ${t.bad ? "bad" : ""}`}><span>{t.text}</span>{t.action && <button className="btn small" onClick={() => (dismiss(t.id), t.action!.run())}>{t.action.label}</button>}<button className="btn icon small" aria-label="Dismiss" onClick={() => dismiss(t.id)}><X size={14} /></button></div>)}
      </div>
      {form && <Guard key={`xfa${form.id}`}><XfaView tab={form} /></Guard>}
      <Dialogs />
      {blocking && <div className="veil" role="alertdialog" aria-busy="true" aria-label={blocking}><div className="modal"><p>{blocking}</p></div></div>}
      <div className="dropveil" aria-hidden>Drop files to open them</div>
    </div>
  );
}
