import { Minus, Plus, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { call, errorOf } from "../api";
import { ask, fail, hooks, openFile, set, toast } from "../store";
import type { Tab } from "../types";
import { Btn } from "../ui/bits";
import { blocking, folderOf, stem, target } from "./save";

interface News { dirty?: number[]; cursor?: number; pages?: [number, number][]; ask?: { text: string; kind: number }; text?: string; field?: number }
const CURSORS = ["default", "nesw-resize", "nwse-resize", "text", "text", "pointer"];
/** Keys the form gets as key presses; everything else arrives as text. */
const KEYS: Record<string, number> = { Backspace: 8, Tab: 9, Enter: 13, Escape: 27, End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Delete: 46, PageUp: 33, PageDown: 34 };
const TYPED: Record<string, string> = { Backspace: "\b", Enter: "\r", Tab: "\t" };
/** 1 OK, 2 Cancel, 3 No, 4 Yes */
const CHOICES: [string, number][][] = [[["OK", 1]], [["OK", 1], ["Cancel", 2]], [["Yes", 4], ["No", 3]], [["Yes", 4], ["No", 3], ["Cancel", 2]]];
const modsOf = (e: { shiftKey: boolean; ctrlKey: boolean; altKey: boolean }) => (e.shiftKey ? 1 : 0) | (e.ctrlKey ? 2 : 0) | (e.altKey ? 4 : 0);

export function XfaView({ tab }: { tab: Tab }) {
  const [pages, setPages] = useState<[number, number][] | null>(null), [zoom, setZoom] = useState(1.25), [error, setError] = useState(""), [question, setQuestion] = useState<{ text: string; kind: number; answer: (n: number) => void } | null>(null);
  const area = useRef<HTMLDivElement>(null), keys = useRef<HTMLTextAreaElement>(null), queue = useRef<Promise<unknown>>(Promise.resolve()), moving = useRef(false), down = useRef(false), page = useRef(0), closed = useRef(false);
  const canvases = useRef(new Map<number, HTMLCanvasElement>()), seen = useRef(new Set<number>()), scale = useRef(zoom);
  scale.current = zoom;
  /** One request after the other: the form can stop in the middle of one to ask something. */
  const next = <T,>(f: () => Promise<T>): Promise<T> => {
    const p = queue.current.then(f);
    queue.current = p.catch(() => undefined);
    return p;
  };
  const broken = (e: unknown) => {
    if (!closed.current) setError(errorOf(e).message);
  };
  const draw = (i: number) => void next(async () => {
    const c = canvases.current.get(i);
    if (!c || closed.current || !seen.current.has(i)) return;
    const w = Math.round(c.clientWidth * devicePixelRatio), b = await call<ArrayBuffer>("xfa_page", { doc: tab.id, page: i, width: w }), [x, y] = new Uint32Array(b, 0, 2);
    c.width = x;
    c.height = y;
    c.getContext("2d")!.putImageData(new ImageData(new Uint8ClampedArray(b, 8), x, y), 0, 0);
    c.dataset.drawn = String(Number(c.dataset.drawn ?? 0) + 1);
  }).catch(broken);
  const take = (n: News) => {
    if (n.pages) {
      setPages(n.pages);
      setTimeout(() => seen.current.forEach(draw));
    } else n.dirty?.forEach(draw);
    if (n.cursor !== undefined && area.current) area.current.style.cursor = CURSORS[n.cursor] ?? "default";
  };
  const send = (event: Record<string, unknown>) => next(async () => {
    if (closed.current) return {} as News;
    let n = await call<News>("xfa_event", { doc: tab.id, event });
    while (n.ask) {
      const q = n.ask, value = await new Promise<number>((answer) => setQuestion({ ...q, answer }));
      setQuestion(null);
      n = await call<News>("xfa_event", { doc: tab.id, event: { op: "answer", value } });
    }
    take(n);
    return n;
  });
  const act = (event: Record<string, unknown>) => void send(event).catch(broken);

  const leave = async () => {
    if (!closed.current && !error && pages) {
      const changed = await next(() => call<boolean>("xfa_changed", { doc: tab.id })).catch(() => false);
      if (changed) {
        const a = await ask<"save" | "discard">("unsaved", { name: tab.name });
        if (!a || (a === "save" && !(await save(false)))) return false;
      }
    }
    closed.current = true;
    set({ xfa: null });
    return true;
  };
  const save = async (stay = true) => {
    const path = await target("Save the filled-in form", `${stem(tab.path)} (filled in)`, folderOf(tab.path));
    if (!path) return false;
    try {
      const saved = await blocking("Saving…", () => next(() => call<string>("xfa_save", { doc: tab.id, path })));
      set((s) => ({ libraryRev: s.libraryRev + 1 }));
      toast("Saved the filled-in form", false, { label: "Open", run: () => void (async () => (await leave()) && openFile(saved))() });
      if (stay) seen.current.forEach(draw);
      return true;
    } catch (e) {
      const { code, message } = errorOf(e);
      fail({ code, message: code === "signed" ? "This form is signed. Filling it in would make the signature invalid, so it was not saved." : message });
      return false;
    }
  };
  useEffect(() => {
    closed.current = false;
    hooks.leaveForm = leave;
    return () => void (hooks.leaveForm = async () => true);
  });
  useEffect(() => {
    void next(() => call<News>("xfa_open", { doc: tab.id })).then(take).catch(broken);
    // The text cursor and scripts that wait for a moment.
    let busy = false;
    const t = setInterval(() => {
      if (busy || closed.current || document.hidden) return;
      busy = true;
      void send({ kind: "tick" }).catch(() => undefined).finally(() => (busy = false));
    }, 500);
    return () => {
      clearInterval(t);
      closed.current = true;
      void queue.current.then(() => call("xfa_close", { doc: tab.id }));
    };
  }, []);
  // Only pages in view are drawn.
  useEffect(() => {
    if (!pages) return;
    const o = new IntersectionObserver((es) => es.forEach((e) => {
      const i = Number((e.target as HTMLElement).dataset.page);
      if (!e.isIntersecting) return void seen.current.delete(i);
      seen.current.add(i);
      draw(i);
    }), { root: area.current, rootMargin: "300px" });
    seen.current.clear();
    canvases.current.forEach((c) => o.observe(c));
    return () => o.disconnect();
  }, [pages, zoom]);

  const at = (e: { clientX: number; clientY: number }, i: number) => {
    const b = canvases.current.get(i)!.getBoundingClientRect();
    return { page: i, x: (e.clientX - b.left) / scale.current, y: (e.clientY - b.top) / scale.current };
  };
  const onDown = (e: React.PointerEvent, i: number) => {
    if (e.button) return;
    e.preventDefault();
    page.current = i;
    down.current = true;
    e.currentTarget.setPointerCapture(e.pointerId);
    // The keyboard writes into an invisible text box at this place, so that input methods for other languages work.
    const k = keys.current!, b = area.current!.getBoundingClientRect();
    k.style.left = `${e.clientX - b.left + area.current!.scrollLeft}px`;
    k.style.top = `${e.clientY - b.top + area.current!.scrollTop}px`;
    k.focus({ preventScroll: true });
    act({ kind: "down", mods: modsOf(e), ...at(e, i) });
  };
  const onMove = (e: React.PointerEvent, i: number) => {
    if (moving.current) return;
    moving.current = true;
    void send({ kind: "move", mods: modsOf(e) | (down.current ? 16 : 0), ...at(e, i) }).catch(broken).finally(() => (moving.current = false));
  };
  const onKey = (e: React.KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    const c = e.ctrlKey && !e.altKey && e.key.toLowerCase(), go = (event: Record<string, unknown>) => (e.preventDefault(), act(event));
    if (c === "s") return void (e.preventDefault(), save());
    if (c === "a") return go({ kind: "all" });
    if (c === "z") return go({ kind: e.shiftKey ? "redo" : "undo" });
    if (c === "y") return go({ kind: "redo" });
    if (c === "c" || c === "x") {
      e.preventDefault();
      return void send({ kind: "copy" }).then(async (n) => {
        if (!n.text) return;
        await navigator.clipboard.writeText(n.text);
        if (c === "x") act({ kind: "paste", text: "" });
      }).catch(broken);
    }
    if (!(e.key in KEYS)) return;
    go({ kind: "key", key: KEYS[e.key], mods: modsOf(e) });
    if (e.key in TYPED) act({ kind: "type", text: TYPED[e.key], mods: modsOf(e) });
  };
  const typed = (k: HTMLTextAreaElement) => {
    const text = k.value.replace(/\n/g, "\r");
    k.value = "";
    if (text) act({ kind: "type", text });
  };
  const resize = (z: number) => setZoom(Math.min(4, Math.max(0.5, z)));
  return (
    <section className="xfa" aria-label="XFA form" onKeyDown={(e) => e.stopPropagation()}>
      <header className="toolbar">
        <b className="clip">{tab.name}</b><span className="grow" />
        <Btn icon={<Minus size={16} />} tip="Smaller" onClick={() => resize(zoom / 1.2)} /><span>{Math.round(zoom * 100)}%</span><Btn icon={<Plus size={16} />} tip="Larger" onClick={() => resize(zoom * 1.2)} />
        <Btn label="Save a copy…" disabled={!pages || !!error} onClick={() => void save()} /><Btn icon={<X size={16} />} label="Close the form" onClick={() => void leave()} />
      </header>
      {error ? <div className="notice" role="alert">{error}</div> : <div className="notice" role="note">This form runs separately from the app and without access to your files or the internet. Its buttons for sending or printing do nothing here. The filled-in form is saved as a new file.</div>}
      <div className="xfapages" ref={area}>
        {!pages && !error && <p role="status">Opening the form…</p>}
        {!error && pages?.map(([w, h], i) => (
          <canvas key={i} data-page={i} aria-label={`Form page ${i + 1}`} ref={(c) => void (c ? canvases.current.set(i, c) : canvases.current.delete(i))} style={{ width: w * zoom, height: h * zoom }}
            onPointerDown={(e) => onDown(e, i)} onPointerMove={(e) => onMove(e, i)} onPointerUp={(e) => { down.current = false; if (!e.button) act({ kind: "up", mods: modsOf(e), ...at(e, i) }); }} onDoubleClick={(e) => act({ kind: "double", mods: modsOf(e), ...at(e, i) })} />
        ))}
        <textarea ref={keys} className="keys" aria-label="Text for the form" autoComplete="off" spellCheck={false} onKeyDown={onKey} onPaste={(e) => { e.preventDefault(); act({ kind: "paste", text: e.clipboardData.getData("text/plain") }); }}
          onInput={(e) => !(e.nativeEvent as InputEvent).isComposing && typed(e.currentTarget)} onCompositionEnd={(e) => typed(e.currentTarget)} />
      </div>
      {question && (
        <div className="veil"><div className="modal" role="alertdialog" aria-label="Question from the form"><h2>The form says</h2><p className="wrap">{question.text}</p>
          <div className="actions">{(CHOICES[question.kind] ?? CHOICES[0]).map(([name, n], i) => <button key={n} className={`btn ${i ? "" : "primary"}`} autoFocus={!i} onClick={() => question.answer(n)}>{name}</button>)}</div>
        </div></div>
      )}
    </section>
  );
}
