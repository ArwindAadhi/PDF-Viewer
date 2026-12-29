import { useEffect, useRef, useState } from "react";
import { open as pick } from "@tauri-apps/plugin-dialog";
import { ChevronDown, Signature as Icon, Trash2 } from "lucide-react";
import { call, ORIGIN } from "../api";
import { activeTab, ask, fail, set } from "../store";
import { menuExtras } from "./extras";
import { Item, Menu } from "../ui/bits";

export interface StoredImage { key: string; w: number; h: number }
let saved: StoredImage[] | null = null;

export function SignatureMenu() {
  const [list, setList] = useState<StoredImage[]>(saved ?? []);
  useEffect(() => {
    if (!saved) call<StoredImage[] | null>("get_setting", { key: "signatures" }).then((s) => setList((saved = s ?? []))).catch(fail);
  }, []);
  const keep = (l: StoredImage[]) => {
    setList((saved = l));
    call("set_setting", { key: "signatures", value: l }).catch(fail);
  };
  const use = (image: StoredImage) => set({ image, tool: "image", selected: null });
  const draw = async () => {
    const png = await ask<number[]>("signature");
    if (!png) return;
    const im = await call<StoredImage>("store_drawing", { png }).catch((e) => (fail(e), null));
    if (im) (keep([im, ...list.filter((x) => x.key !== im.key)].slice(0, 12)), use(im));
  };
  const file = async (remember: boolean) => {
    const path = await pick({ filters: [{ name: "Pictures", extensions: ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"] }] });
    if (typeof path !== "string") return;
    const im = await call<StoredImage>("import_image", { path }).catch((e) => (fail(e), null));
    if (im) (remember && keep([im, ...list.filter((x) => x.key !== im.key)].slice(0, 12)), use(im));
  };
  return (
    <Menu tip="Signature and pictures" button={<><Icon size={16} /><ChevronDown size={13} /></>}>
      {list.map((s) => (
        <div key={s.key} className="sigrow">
          <button role="menuitem" className="sig" onClick={() => use(s)} aria-label="Place this signature"><img src={`${ORIGIN}/image/${s.key}`} alt="" /></button>
          <button className="btn icon" title="Forget this signature" aria-label="Forget this signature" onClick={() => keep(list.filter((x) => x.key !== s.key))}><Trash2 size={14} /></button>
        </div>
      ))}
      <Item onClick={draw}>Draw a signature…</Item>
      <Item onClick={() => file(true)}>Signature from a picture…</Item>
      <Item onClick={() => file(false)}>Insert a picture…</Item>
      <p className="menunote">These place a picture of your signature.</p>
      {menuExtras.sign && <Item onClick={() => menuExtras.sign!(activeTab()!)}>Sign with a certificate…</Item>}
    </Menu>
  );
}

export function SignaturePad({ done }: { done: (v: number[] | null) => void }) {
  const c = useRef<HTMLCanvasElement>(null);
  const strokes = useRef<[number, number][][]>([]);
  const [any, setAny] = useState(false);
  const draw = () => {
    const g = c.current!.getContext("2d")!;
    g.clearRect(0, 0, 1040, 400);
    g.lineWidth = 6;
    g.lineCap = g.lineJoin = "round";
    g.strokeStyle = "#14233c";
    for (const s of strokes.current) {
      g.beginPath();
      g.moveTo(...s[0]);
      for (let i = 1; i < s.length; i++) g.quadraticCurveTo(...s[i - 1], (s[i - 1][0] + s[i][0]) / 2, (s[i - 1][1] + s[i][1]) / 2);
      g.lineTo(...s[s.length - 1]);
      g.stroke();
    }
  };
  const at = (e: React.PointerEvent): [number, number] => {
    const b = c.current!.getBoundingClientRect();
    return [((e.clientX - b.left) / b.width) * 1040, ((e.clientY - b.top) / b.height) * 400];
  };
  const ok = async () => {
    const p = strokes.current.flat(), x = p.map((v) => v[0]), y = p.map((v) => v[1]);
    const [l, t] = [Math.min(...x) - 8, Math.min(...y) - 8], w = Math.max(...x) - l + 8, h = Math.max(...y) - t + 8;
    const o = new OffscreenCanvas(Math.ceil(w), Math.ceil(h));
    o.getContext("2d")!.drawImage(c.current!, -l, -t);
    done([...new Uint8Array(await (await o.convertToBlob({ type: "image/png" })).arrayBuffer())]);
  };
  return (
    <>
      <h2>Draw your signature</h2>
      <canvas ref={c} width={1040} height={400} className="pad" aria-label="Signature drawing area"
        onPointerDown={(e) => { c.current!.setPointerCapture(e.pointerId); strokes.current.push([at(e)]); setAny(true); draw(); }}
        onPointerMove={(e) => { if (e.buttons) { strokes.current[strokes.current.length - 1]?.push(at(e)); draw(); } }} />
      <p className="muted">The picture is stored only on this computer.</p>
      <div className="actions">
        <button className="btn" onClick={() => { strokes.current = []; setAny(false); draw(); }}>Clear</button><span className="grow" />
        <button className="btn" onClick={() => done(null)}>Cancel</button><button className="btn primary" disabled={!any} onClick={ok}>Use signature</button>
      </div>
    </>
  );
}
