import { useEffect, useState } from "react";
import { call, channel, errorOf, newId } from "../api";
import { ask, fail, hooks, toast, useStore } from "../store";
import { Actions } from "../ui/Dialogs";
import { extraDialogs } from "../ui/extra";
import { WINDOWS } from "../platform";
import { blocking } from "./save";
import { parsePages } from "./PageTools";

interface Printer { name: string; default: boolean; color: boolean; duplex: boolean; maxCopies: number }
let last = { printer: "", sides: "one", gray: false, fit: true };

function PrintDialog({ p, done }: { p: { doc: number }; done: (v: unknown) => void }) {
  const t = useStore((s) => s.tabs.find((x) => x.id === p.doc))!;
  const [list, setList] = useState<Printer[] | null>(null), [o, setO] = useState(last);
  const [which, setWhich] = useState(t.picked.length ? "picked" : "all"), [range, setRange] = useState(""), [copies, setCopies] = useState("1"), [collate, setCollate] = useState(true);
  const [run, setRun] = useState<{ id: string; text: string } | null>(null);
  useEffect(() => void call<Printer[]>("printers").then((l) => {
    setList(l);
    if (!l.some((x) => x.name === o.printer)) setO((v) => ({ ...v, printer: (l.find((x) => x.default) ?? l[0])?.name ?? "" }));
  }).catch((e) => (fail(e), done(null))), []);
  if (!list) return <p>Looking for printers…</p>;
  const printer = list.find((x) => x.name === o.printer), uids = t.state.pages.map((x) => x.uid);
  const chosen = which === "all" ? uids : which === "current" ? [uids[t.view.page]] : which === "picked" ? uids.filter((u) => t.picked.includes(u)) : parsePages(range, t);
  const n = +copies, ready = !!printer && !!chosen && Number.isInteger(n) && n >= 1 && n <= 999 && !run;
  const go = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!ready) return;
    last = o;
    const id = newId("p");
    setRun({ id, text: "Preparing…" });
    const on = channel<{ done: number; total: number; name: string }>((m) => setRun({ id, text: m.name === "Printing" ? `Page ${m.done + 1} of ${m.total}` : "Preparing…" }));
    try {
      const count = await call<number>("print_document", { doc: t.id, id, on, job: { ...o, sides: printer!.duplex ? o.sides : "one", pages: chosen!.map((u) => uids.indexOf(u)), copies: n, collate, date: new Date().toLocaleDateString(), output: null } });
      toast(`Sent ${count} ${count === 1 ? "page" : "pages"} to ${o.printer}`);
      done(true);
    } catch (x) {
      if (errorOf(x).code === "cancelled") toast(errorOf(x).message); else fail(x);
      setRun(null);
    }
  };
  if (!list.length) return <><h2>No printer found</h2><p>Add a printer in Windows Settings, then try again.</p><Actions><button className="btn primary" onClick={() => done(null)}>Close</button></Actions></>;
  return (
    <form onSubmit={go}>
      <h2>Print {t.name}</h2>
      <div className="grid2">
        <label>Printer<select value={o.printer} onChange={(e) => setO({ ...o, printer: e.target.value })}>{list.map((x) => <option key={x.name}>{x.name}</option>)}</select></label>
        <label>Copies<input type="text" inputMode="numeric" value={copies} onChange={(e) => setCopies(e.target.value.replace(/\D/g, ""))} /></label>
        <label>Pages<select value={which} onChange={(e) => setWhich(e.target.value)}><option value="all">All {uids.length}</option><option value="current">This page ({t.view.page + 1})</option>{t.picked.length > 0 && <option value="picked">{t.picked.length} selected</option>}<option value="range">Page numbers…</option></select></label>
        {which === "range" ? <label>Page numbers<input type="text" autoFocus placeholder="2-4, 9" value={range} onChange={(e) => setRange(e.target.value)} /></label> : <span />}
        <label>Size<select value={o.fit ? "fit" : "actual"} onChange={(e) => setO({ ...o, fit: e.target.value === "fit" })}><option value="fit">Fit to paper</option><option value="actual">Actual size</option></select></label>
        {printer?.duplex ? <label>Sides<select value={o.sides} onChange={(e) => setO({ ...o, sides: e.target.value })}><option value="one">One side</option><option value="long">Both sides, turn on long edge</option><option value="short">Both sides, turn on short edge</option></select></label> : <span />}
      </div>
      <p className="row"><label className="check"><input type="checkbox" checked={o.gray} onChange={(e) => setO({ ...o, gray: e.target.checked })} /> Black and white</label>{n > 1 && <label className="check"><input type="checkbox" checked={collate} onChange={(e) => setCollate(e.target.checked)} /> Keep copies in order</label>}</p>
      <p className="muted" role="status">{run ? run.text : which === "range" && range && !chosen ? "These are not pages of this document." : "Annotations and filled-in fields are printed too."}</p>
      <Actions><button type="button" className="btn" onClick={() => (run ? void call("cancel", { ids: [run.id] }) : done(null))}>{run ? "Stop" : "Cancel"}</button><button className="btn primary" disabled={!ready}>Print</button></Actions>
    </form>
  );
}
extraDialogs.print = PrintDialog;
hooks.print = WINDOWS ? (id) => void ask("print", { doc: id }) : (id) =>
  // Android's own print window, or Preview on a Mac, offers printers, pages and copies.
  void blocking("Preparing to print…", () => call("print_copy", { doc: id, date: new Date().toLocaleDateString() })).catch(fail);
