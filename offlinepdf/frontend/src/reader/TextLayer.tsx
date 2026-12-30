import { useEffect, useRef, useState } from "react";
import { TriangleAlert } from "lucide-react";
import { call, errorOf } from "../api";
import { matrix, toPage } from "../geometry";
import { applyState, change, get, hooks, set, useStore } from "../store";
import type { DocState, Geom, PageView, Tab } from "../types";

type Point = [number, number];
interface Block { id: number; text: string; quad: Point[]; refuse: string | null }
/** Bottom and top of the cursor before each character and after the last, with the line each one is in. */
interface Typed { state: DocState; block: number; carets: [number, number, number, number][]; rows: number[]; closest: string[]; crowded: boolean; quad: Point[] }
interface Live extends Omit<Typed, "state"> { start: string; a: number; b: number }

/** Characters that need two places in JavaScript text are one place for the cursor. */
const chars = (s: string, at: number) => [...s.slice(0, at)].length;
const units = (s: string, at: number) => [...s].slice(0, at).join("").length;

function nearest(l: Pick<Live, "carets" | "rows">, [x, y]: Point): number {
  const far = l.carets.map(([x0, y0, x1, y1]) => {
    const h = Math.hypot(x1 - x0, y1 - y0) || 1, up = [(x1 - x0) / h, (y1 - y0) / h];
    const dx = x - (x0 + x1) / 2, dy = y - (y0 + y1) / 2;
    return [Math.abs(dx * up[0] + dy * up[1]), Math.abs(dx * up[1] - dy * up[0])];
  });
  const row = l.rows[far.reduce((m, v, i) => (v[0] < far[m][0] - 0.01 ? i : m), 0)];
  let best = -1;
  far.forEach((v, i) => l.rows[i] === row && (best < 0 || v[1] < far[best][1]) && (best = i));
  return best;
}
/** One area per line between two places. */
function areas(l: Live): string[] {
  const [from, to] = [Math.min(l.a, l.b), Math.max(l.a, l.b)], out: string[] = [];
  for (let i = from; i < to; ) {
    let j = i;
    while (j < to && l.rows[j + 1] === l.rows[i]) j++;
    const p = l.carets[i], q = l.carets[j];
    if (j > i) out.push(`${p[0]},${p[1]} ${q[0]},${q[1]} ${q[2]},${q[3]} ${p[2]},${p[3]}`);
    i = j + 1;
  }
  return out;
}

const note = (text: string, warn = false) => {
  const n = get().textNote;
  if (n?.text !== text || n.warn !== warn) set({ textNote: text ? { text, warn } : null });
};

export function TextLayer({ tab, page, geom, active }: { tab: Tab; page: PageView; geom: Geom; active: boolean }) {
  const [found, setFound] = useState<{ blocks: Block[]; scan: boolean } | null>(null);
  const [live, setLive] = useState<Live | null>(null);
  const area = useRef<HTMLTextAreaElement>(null), svg = useRef<SVGSVGElement>(null);
  /** What is being typed, for code that runs between two drawings. */
  const now = useRef<{ block: number; good: string; goodAt: number; next: string | null; busy: Promise<void> | null } | null>(null);
  const doc = tab.id, uid = page.uid;

  useEffect(() => {
    if (live) return;
    let on = true;
    call<{ blocks: Block[]; scan: boolean }>("text_blocks", { doc, uid }).then((f) => {
      if (on) setFound(f);
    }).catch((e) => on && active && note(errorOf(e).message, true));
    return () => void (on = false);
  }, [doc, uid, page.key, !live]);
  useEffect(() => {
    if (!active || !found || live) return;
    if (found.scan) note("This page is a picture, such as a scan. It contains no text that could be edited.", true);
    else if (!found.blocks.length) note("There is no text on this page.");
    else if (get().textNote?.warn) note("");
  }, [active, found]);

  const show = (t: Typed, a: number, b: number, start: string) => {
    applyState(t.state);
    setLive({ ...t, start, a, b });
    note(
      t.crowded ? "The text now touches something else on the page or runs out of its area. Shorten it, or press Enter to begin a new line."
        : t.closest.length ? `This PDF's own font lacks some of these letters. They are written in the closest font on this computer: ${t.closest.join(", ")}.` : "",
      t.crowded,
    );
  };
  const place = () => {
    const t = area.current!, back = t.selectionDirection === "backward";
    return [chars(t.value, back ? t.selectionEnd : t.selectionStart), chars(t.value, back ? t.selectionStart : t.selectionEnd)] as const;
  };
  /** Sends the newest text; what is typed meanwhile follows as soon as the answer is there. */
  const send = () => {
    const n = now.current;
    if (!n || n.busy) return;
    n.busy = (async () => {
      while (n.next !== null) {
        const text = n.next;
        n.next = null;
        try {
          const t = await change<Typed>("text_draft", { doc, uid, block: n.block, text });
          n.good = text;
          if (now.current !== n || !area.current) continue;
          const [a, b] = place(), max = t.carets.length - 1;
          n.goodAt = area.current.selectionEnd;
          show(t, Math.min(a, max), Math.min(b, max), live?.start ?? n.good);
        } catch (e) {
          n.next = null;
          note(errorOf(e).message, true);
          if (now.current === n && area.current) {
            area.current.value = n.good;
            area.current.setSelectionRange(n.goodAt, n.goodAt);
          }
        }
      }
      n.busy = null;
    })();
  };
  const finish = async () => {
    const n = now.current;
    if (!n) return;
    while (n.busy) await n.busy;
    if (now.current !== n) return;
    now.current = null;
    hooks.finishText = async () => undefined;
    setLive(null);
    try {
      applyState(await change<DocState>("text_end", { doc, keep: true }));
    } catch (e) {
      note(errorOf(e).message, true);
    }
  };
  const last = useRef(finish);
  last.current = finish;
  // A page that is scrolled far away, or another tool, ends typing and keeps the words.
  useEffect(() => () => void last.current(), []);

  const at = (e: { clientX: number; clientY: number }): Point => {
    const b = svg.current!.getBoundingClientRect();
    return toPage(geom, ((e.clientX - b.left) / b.width) * page.w, ((e.clientY - b.top) / b.height) * page.h);
  };
  const select = (a: number, b: number) => {
    const t = area.current;
    if (!t) return;
    const [x, y] = [units(t.value, a), units(t.value, b)];
    t.setSelectionRange(Math.min(x, y), Math.max(x, y), y < x ? "backward" : "forward");
    setLive((l) => l && { ...l, a, b });
  };
  const start = async (b: Block, p: Point) => {
    await hooks.finishText();
    if (b.refuse) return note(b.refuse, true);
    try {
      const t = await change<Typed>("text_draft", { doc, uid, block: b.id, text: b.text });
      const i = nearest(t, p);
      now.current = { block: b.id, good: b.text, goodAt: units(b.text, i), next: null, busy: null };
      hooks.finishText = () => last.current();
      note("");
      show(t, i, i, b.text);
      requestAnimationFrame(() => {
        area.current?.focus({ preventScroll: true });
        select(i, i);
      });
    } catch (e) {
      note(errorOf(e).message, true);
    }
  };
  const drag = useRef<number | null>(null);
  const down = (e: React.PointerEvent, b: Block | null) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    if (b) return void start(b, at(e));
    const i = nearest(live!, at(e));
    area.current!.focus({ preventScroll: true });
    svg.current!.setPointerCapture(e.pointerId);
    drag.current = e.shiftKey ? live!.a : i;
    select(drag.current, i);
  };
  /** Two clicks take a word, three take everything. */
  const clicks = (e: React.MouseEvent) => {
    if (e.detail < 2 || !area.current || !live) return;
    const text = [...area.current.value];
    if (e.detail > 2) return select(0, text.length);
    const word = (c?: string) => c !== undefined && /[\p{L}\p{N}\p{M}_'’\u00ad-]/u.test(c);
    let x = nearest(live, at(e)), y = x;
    while (x > 0 && word(text[x - 1])) x--;
    while (word(text[y])) y++;
    select(x, y);
  };
  const move = (e: React.PointerEvent) => {
    if (drag.current !== null && live) select(drag.current, nearest(live, at(e)));
  };
  const key = (e: React.KeyboardEvent) => {
    const l = live!, c = e.ctrlKey || e.metaKey;
    if (e.key === "Escape") {
      e.stopPropagation();
      e.preventDefault();
      return void finish();
    }
    if (e.key === "Tab") return e.preventDefault();
    let to = -1;
    const i = Math.min(l.b, l.rows.length - 1), row = l.rows[i];
    if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      const next = row + (e.key === "ArrowUp" ? -1 : 1), other = l.rows.findIndex((r) => r === next);
      if (other < 0) to = e.key === "ArrowUp" ? 0 : l.rows.length - 1;
      else {
        const [x0, y0, x1, y1] = l.carets[i], o = l.carets[other];
        // The same place along the line, moved to the other one.
        const h = Math.hypot(x1 - x0, y1 - y0) || 1, up = [(x1 - x0) / h, (y1 - y0) / h];
        const d = (o[0] - x0) * up[0] + (o[1] - y0) * up[1];
        to = nearest(l, [(x0 + x1) / 2 + up[0] * d, (y0 + y1) / 2 + up[1] * d]);
      }
    } else if (e.key === "Home") to = c ? 0 : l.rows.indexOf(row);
    else if (e.key === "End") to = c ? l.rows.length - 1 : l.rows.lastIndexOf(row);
    if (to < 0) return;
    e.preventDefault();
    select(e.shiftKey ? l.a : to, to);
  };
  const caret = live?.carets[Math.min(live.b, live.carets.length - 1)];
  const spot = caret && [((caret[0] + caret[2]) / 2 - 0), (caret[1] + caret[3]) / 2];
  return (
    <>
      <svg ref={svg} className="textlayer" viewBox={`0 0 ${page.w} ${page.h}`} onClick={clicks} onPointerMove={move} onPointerUp={() => (drag.current = null)} onPointerCancel={() => (drag.current = null)}>
        <g transform={matrix(geom)}>
          {found?.blocks.filter((b) => b.id !== live?.block).map((b) => (
            <polygon key={b.id} data-block={b.id} className={`tb ${b.refuse ? "no" : ""}`} points={b.quad.map((p) => p.join()).join(" ")} onPointerDown={(e) => down(e, b)}>
              {b.refuse && <title>{b.refuse}</title>}
            </polygon>
          ))}
          {live && <>
            <polygon data-block={live.block} className={`tb now ${live.crowded ? "crowded" : ""}`} points={live.quad.map((p) => p.join()).join(" ")} onPointerDown={(e) => down(e, null)} />
            {live.a !== live.b && areas(live).map((p, i) => <polygon key={i} className="sel" points={p} />)}
            {caret && <line key={live.b + live.carets.length * 1e6} className="caret" x1={caret[0]} y1={caret[1]} x2={caret[2]} y2={caret[3]} />}
          </>}
        </g>
      </svg>
      {live && spot && (
        <textarea ref={area} key={live.block} className="textinput" aria-label="Text of the PDF" spellCheck={false} defaultValue={live.start} style={spotStyle(geom, page, spot as Point)}
          onInput={(e) => {
            const n = now.current;
            if (!n) return;
            n.next = e.currentTarget.value.replace(/\t/g, " ");
            send();
          }}
          onSelect={() => {
            const n = now.current;
            if (!n || n.busy || !area.current) return;
            const [a, b] = place();
            setLive((l) => l && (l.a !== a || l.b !== b) ? { ...l, a, b } : l);
          }}
          onKeyDown={key} onBlur={() => document.hasFocus() && void finish()} />
      )}
    </>
  );
}
/** The real input is invisible and stands at the cursor, where Windows shows its word suggestions. */
function spotStyle(geom: Geom, page: PageView, p: Point) {
  const m = matrix(geom).slice(7, -1).split(" ").map(Number);
  return { left: `${((m[0] * p[0] + m[2] * p[1] + m[4]) / page.w) * 100}%`, top: `${((m[1] * p[0] + m[3] * p[1] + m[5]) / page.h) * 100}%` };
}

export function TextBar({ tab }: { tab: Tab }) {
  const n = useStore((s) => s.textNote);
  useEffect(() => () => {
    set({ textNote: null });
    void call("text_done", { doc: tab.id }).catch(() => undefined);
  }, [tab.id]);
  return (
    <div className="toolbar annotbar textbar" role="status">
      {n?.warn && <TriangleAlert size={16} aria-hidden />}
      <span className={n?.warn ? "warn" : "hint"}>{n?.text || "Click on text in the page to change it. Esc finishes, Undo takes a change back."}</span>
    </div>
  );
}
