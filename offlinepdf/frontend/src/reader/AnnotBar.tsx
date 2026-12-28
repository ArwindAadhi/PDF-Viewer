import { ArrowUpRight, Circle, Eraser, Highlighter, Minus, PenLine, Square, StickyNote, Strikethrough, Type, Underline } from "lucide-react";
import { set, useStore, type Tool, type ToolStyle } from "../store";
import type { Annot, Tab } from "../types";
import { Btn } from "../ui/bits";
import { markSelection, MARKUP, measure, put } from "./annots";
import { SignatureMenu } from "./Signature";

const TOOLS: [Tool, string, React.ReactNode][] = [
  ["highlight", "Highlight text", <Highlighter size={16} />], ["underline", "Underline text", <Underline size={16} />], ["strikeout", "Strike through text", <Strikethrough size={16} />],
  ["ink", "Pen (P)", <PenLine size={16} />], ["marker", "Highlighter pen", <Highlighter size={16} strokeWidth={3} />], ["eraser", "Eraser (E)", <Eraser size={16} />],
  ["text", "Text (T)", <Type size={16} />], ["note", "Sticky note (N)", <StickyNote size={16} />],
  ["rect", "Rectangle", <Square size={16} />], ["ellipse", "Ellipse", <Circle size={16} />], ["line", "Line", <Minus size={16} />], ["arrow", "Arrow", <ArrowUpRight size={16} />],
];
const COLORS = ["#ffd84d", "#8fd694", "#7fc4f5", "#f5a3c7", "#c8372d", "#1f4fa3", "#2e7d4f", "#1a1a1a"];

export function AnnotBar({ tab }: { tab: Tab }) {
  const tool = useStore((s) => s.tool), styles = useStore((s) => s.styles), selected = useStore((s) => s.selected);
  const sel = tab.state.annots.find((a) => a.id === selected);
  const kind = sel?.kind ?? (tool in styles ? tool : null);
  const st: ToolStyle | null = sel ? { color: sel.color, width: sel.width, opacity: sel.opacity, size: sel.size, fill: sel.fill ?? null } : kind ? styles[kind] : null;
  const change = (p: Partial<ToolStyle>) => {
    if (sel) {
      const a: Annot = { ...sel, ...p };
      if (p.size && sel.kind === "text") {
        const [w, h] = measure(sel.text ?? "", p.size), [bw, bh] = sel.turn % 2 ? [h, w] : [w, h];
        a.rect = [sel.rect[0], sel.rect[3] - bh, sel.rect[0] + bw, sel.rect[3]];
      }
      void put(tab.id, a);
    }
    if (kind && styles[kind]) set((s) => ({ styles: { ...s.styles, [kind]: { ...s.styles[kind], ...p } } }));
  };
  const has = (...k: string[]) => kind !== null && k.includes(kind);
  return (
    <div className="toolbar annotbar" role="toolbar" aria-label="Annotation tools">
      {TOOLS.map(([t, tip, icon]) => (
        <Btn key={t} icon={icon} tip={tip} on={tool === t} onClick={async () => {
          // With text already selected, the markup buttons act on it right away.
          if (MARKUP.includes(t) && tab.sel && (await markSelection(tab.id, t as "highlight"))) return;
          set({ tool: tool === t ? "select" : t, selected: null });
        }} />
      ))}
      <SignatureMenu />
      <span className="sep" />
      {st && kind !== "image" && <>
        <span className="swatches" role="group" aria-label="Color">
          {COLORS.map((c) => <button key={c} className={`swatch ${st.color === c ? "on" : ""}`} style={{ background: c }} title={c} aria-label={`Color ${c}`} aria-pressed={st.color === c} onClick={() => change({ color: c })} />)}
          <input type="color" title="Other color" aria-label="Other color" value={st.color} onChange={(e) => change({ color: e.target.value })} />
        </span>
        {has("ink", "marker", "rect", "ellipse", "line", "arrow", "underline", "strikeout") && <Num label="Thickness" v={st.width} min={0.5} max={30} step={0.5} on={(width) => change({ width })} />}
        {has("text") && <Num label="Size" v={st.size} min={4} max={144} step={1} on={(size) => change({ size })} />}
        {has("rect", "ellipse", "text") && <label className="check"><input type="checkbox" checked={!!st.fill} onChange={(e) => change({ fill: e.target.checked ? "#ffffff" : null })} /> Fill{st.fill && <input type="color" aria-label="Fill color" value={st.fill} onChange={(e) => change({ fill: e.target.value })} />}</label>}
      </>}
      {st && <Num label="Opacity" v={Math.round(st.opacity * 100)} min={5} max={100} step={5} on={(o) => change({ opacity: o / 100 })} />}
      {!st && <span className="hint">Choose a tool, or click an annotation to change it.</span>}
    </div>
  );
}
const Num = ({ label, v, min, max, step, on }: { label: string; v: number; min: number; max: number; step: number; on: (n: number) => void }) => (
  <label className="num">{label}<input type="number" value={v} min={min} max={max} step={step} onChange={(e) => { const n = parseFloat(e.target.value); if (n >= min && n <= max) on(n); }} /></label>
);
