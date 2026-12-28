import { useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
import { goTo, set } from "../store";
import type { Tab } from "../types";
import { Btn } from "../ui/bits";
import { fileKey, remove } from "./annots";
import { metas } from "./cache";

interface Row { id: string; index: number; label: string; text: string; color?: string }
const NAMES: Record<string, string> = { highlight: "Highlight", underline: "Underline", strikeout: "Strikethrough", ink: "Pen", marker: "Highlighter pen", rect: "Rectangle", ellipse: "Ellipse", line: "Line", arrow: "Arrow", text: "Text", note: "Note", image: "Picture" };
const SUB: Record<number, string> = { 1: "Note", 3: "Text", 4: "Line", 5: "Rectangle", 6: "Ellipse", 7: "Polygon", 8: "Polyline", 9: "Highlight", 10: "Underline", 11: "Squiggly", 12: "Strikethrough", 13: "Stamp", 14: "Caret", 15: "Pen", 17: "Attachment" };

export function AnnotList({ tab }: { tab: Tab }) {
  const [stored, setStored] = useState<Row[]>([]);
  const [at, setAt] = useState(0);
  const { pages, annots, removed } = tab.state;
  useEffect(() => {
    let on = true;
    void (async () => {
      const out: Row[] = [], gone = new Set(removed.map((r) => r.join(":"))), mine = new Set(annots.map((a) => a.id));
      for (let i = 0; i < pages.length && on; i++) {
        const p = pages[i];
        if (p.blank) continue;
        const m = await metas.get(tab.id, p.uid, p.key).catch(() => null);
        for (const f of m?.annots ?? []) {
          const id = `${p.uid}:${fileKey(f)}`;
          if (SUB[f.subtype] && !gone.has(id) && !mine.has(f.name)) out.push({ id, index: i, label: SUB[f.subtype], text: f.contents });
        }
        if (i % 20 === 0 && on) (setStored([...out]), setAt(i));
      }
      if (on) (setStored(out), setAt(pages.length));
    })();
    return () => void (on = false);
  }, [tab.id, pages, annots, removed]);
  const rows: Row[] = [...annots.map((a) => ({ id: a.id, index: pages.findIndex((p) => p.uid === a.page), label: NAMES[a.kind], text: a.text ?? "", color: a.color })), ...stored].sort((a, b) => a.index - b.index);
  return (
    <>
      {at < pages.length && <div className="panelbar muted">Reading page {at + 1} of {pages.length}</div>}
      {rows.length === 0 ? <div className="empty">No annotations. Choose Annotate in the toolbar to add highlights, notes and drawings.</div> : (
        <ul className="scroll list">
          {rows.map((r) => (
            <li key={r.id} className="node tall">
              <button className="label" onClick={() => (goTo(tab.id, r.index), set({ selected: r.id, tool: "select" }))}><b>{r.color && <i className="dot" style={{ background: r.color }} />}{r.label}</b>{r.text && <span className="clip">{r.text}</span>}</button>
              <span className="muted">{r.index + 1}</span><Btn small icon={<Trash2 size={13} />} tip="Delete" onClick={() => remove(tab.id, r.id)} />
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
