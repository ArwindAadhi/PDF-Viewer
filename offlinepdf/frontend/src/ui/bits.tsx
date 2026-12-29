import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { keyName } from "../platform";

export function Btn({ icon, label, on, tip, small, ...p }: { icon?: ReactNode; label?: string; tip?: string; on?: boolean; small?: boolean } & Omit<React.ButtonHTMLAttributes<HTMLButtonElement>, "children">) {
  return (
    <button type="button" title={keyName(tip ?? label ?? "")} aria-label={label ? undefined : tip} aria-pressed={on} {...p} className={`btn ${on ? "on" : ""} ${icon && !label ? "icon" : ""} ${small ? "small" : ""} ${p.className ?? ""}`}>
      {icon}{label && <span>{label}</span>}
    </button>
  );
}

/** Button with a pop-up menu. Closes on choice, Escape or a click elsewhere. */
export function Menu({ button, children, align = "left", tip }: { button: ReactNode; children: ReactNode; align?: "left" | "right"; tip: string }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null), [side, setSide] = useState(align);
  // The menu opens to the other side where it would leave the window or slip under the navigation.
  useLayoutEffect(() => {
    if (!open) return setSide(align);
    const m = box.current!.querySelector(".pop")!.getBoundingClientRect(), a = (box.current!.closest("main") ?? document.body).getBoundingClientRect();
    if (align === "right" ? m.left < a.left : m.right > a.right) setSide(align === "right" ? "left" : "right");
  }, [open]);
  useEffect(() => {
    if (!open) return;
    const away = (e: Event) => !box.current?.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && (e.stopPropagation(), setOpen(false));
    document.addEventListener("pointerdown", away, true);
    document.addEventListener("keydown", esc, true);
    return () => {
      document.removeEventListener("pointerdown", away, true);
      document.removeEventListener("keydown", esc, true);
    };
  }, [open]);
  return (
    <div className="menu" ref={box}>
      <button type="button" className={`btn ${open ? "on" : ""}`} title={tip} aria-label={tip} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)}>{button}</button>
      {open && <div className={`pop ${side}`} role="menu" onClick={(e) => (e.target as Element).closest("[role^=menuitem]") && setOpen(false)}>{children}</div>}
    </div>
  );
}
export const Item = ({ children, on, keys, ...p }: { on?: boolean; keys?: string } & React.ButtonHTMLAttributes<HTMLButtonElement>) => (
  <button type="button" role={on === undefined ? "menuitem" : "menuitemradio"} aria-checked={on} className={`item ${on ? "on" : ""}`} {...p}><span>{children}</span>{keys && <kbd>{keyName(keys)}</kbd>}</button>
);

export const size = (n: number) => (n < 1024 ? `${n} B` : n < 1048576 ? `${(n / 1024).toFixed(0)} KB` : n < 1073741824 ? `${(n / 1048576).toFixed(1)} MB` : `${(n / 1073741824).toFixed(2)} GB`);
export const when = (ms: number | null) => {
  if (!ms) return "";
  const d = new Date(ms), days = Math.floor((new Date().setHours(0, 0, 0, 0) - new Date(ms).setHours(0, 0, 0, 0)) / 864e5);
  return days === 0 ? d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }) : days === 1 ? "Yesterday" : d.toLocaleDateString([], { day: "numeric", month: "short", year: "numeric" });
};
