import { pick, pickSave } from "../files";
import { useEffect, useState } from "react";
import { call, errorOf } from "../api";
import { ask, fail, openFile, set, tabOf, toast } from "../store";
import type { Rect, Tab } from "../types";
import { Btn } from "../ui/bits";
import { Actions, type Body } from "../ui/Dialogs";
import { extraDialogs } from "../ui/extra";
import { WINDOWS } from "../platform";
import { menuExtras } from "./extras";
import { blocking, folderOf, stem, target, today } from "./save";
import type { StoredImage } from "./Signature";

interface Certificate { id: string; name: string; issuer: string; until: string; expired: boolean; selfSigned: boolean }
interface Place { page: number; rect: Rect; turn: number }
const PFX = [{ name: "Certificate files", extensions: ["pfx", "p12"] }];
/** What was filled in before drawing the box. Passwords are not kept. */
let draft: { doc: number; reason: string; location: string; file: string | null; image: string } | null = null;

const Sign: Body = ({ p, done }) => {
  const t = tabOf(p.doc)!, was = draft?.doc === p.doc ? draft : null, place = (p.place ?? null) as Place | null;
  const [where, setWhere] = useState(place ? "box" : "none"), [fields, setFields] = useState<string[]>([]), [images, setImages] = useState<StoredImage[]>([]), [image, setImage] = useState(was?.image ?? "");
  const [file, setFile] = useState<string | null>(was?.file ?? null), [password, setPassword] = useState(""), [list, setList] = useState<Certificate[] | null>(null), [id, setId] = useState(""), [bad, setBad] = useState("");
  const [reason, setReason] = useState(was?.reason ?? ""), [location, setLocation] = useState(was?.location ?? ""), [busy, setBusy] = useState(false);
  const load = async (file: string | null, password: string) => {
    setList(null);
    setBad("");
    try {
      const l = await call<Certificate[]>("certificates", { from: { file, password } });
      setList(l);
      setId(l.find((c) => !c.expired)?.id ?? "");
    } catch (e) {
      setList([]);
      setId("");
      setBad(errorOf(e).code === "password" && !password ? "" : errorOf(e).message);
    }
  };
  useEffect(() => {
    void load(file, "");
    void call<string[]>("signature_fields", { doc: p.doc }).then((f) => { setFields(f); if (!place && f.length) setWhere(`f${f[0]}`); }).catch(() => undefined);
    void call<StoredImage[] | null>("get_setting", { key: "signatures" }).then((s) => setImages(s ?? [])).catch(() => undefined);
  }, []);
  const chosen = list?.find((c) => c.id === id), visible = where !== "none";
  const draw = () => {
    draft = { doc: p.doc, reason, location, file, image };
    done(null);
    set({ tool: "sign", selected: null });
    toast("Draw a box on the page where the signature should appear");
  };
  const choose = async () => {
    const f = await pick({ title: "Certificate file", filters: PFX });
    if (typeof f !== "string") return;
    setFile(f);
    setPassword("");
    await load(f, "");
  };
  const create = async () => {
    const r = await ask<{ path: string; password: string }>("newcert", { folder: folderOf(t.path) });
    if (!r) return;
    setFile(r.path);
    setPassword(r.password);
    await load(r.path, r.password);
  };
  const go = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!chosen || busy) return;
    const path = await target("Save the signed copy", `${stem(t.path)} (signed)`, folderOf(t.path));
    if (!path) return;
    setBusy(true);
    for (let dropSignatures = false; ; ) {
      try {
        const options = { path, from: { file, password }, certificate: id, place: where === "box" ? place : null, field: where[0] === "f" ? where.slice(1) : null, reason, location, image: visible && image ? image : null, date: `${today()} ${new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`, dropSignatures };
        const r = await blocking("Signing…", () => call<{ path: string; count: number }>("sign_document", { doc: p.doc, options }));
        draft = null;
        set((s) => ({ libraryRev: s.libraryRev + 1 }));
        toast("Saved the signed copy", false, { label: "Open", run: () => void openFile(r.path) });
        return done(true);
      } catch (x) {
        if (errorOf(x).code === "signed" && !dropSignatures) {
          dropSignatures = !!(await ask("confirm", { title: "Earlier signatures will be lost", yes: "Sign without them", danger: true, body: "This document is signed already and has edits that are not saved, or it is damaged. It must be written anew, which makes the earlier signatures invalid. To keep them, cancel, undo your edits and sign again." }));
          if (dropSignatures) continue;
        } else if (errorOf(x).code !== "cancelled") setBad(errorOf(x).message);
        return setBusy(false);
      }
    }
  };
  return (
    <form onSubmit={go}>
      <h2>Sign with a certificate</h2>
      <fieldset><legend>Where</legend>
        {fields.map((f) => <label key={f} className="check"><input type="radio" name="where" checked={where === `f${f}`} onChange={() => setWhere(`f${f}`)} /> <span>In the signature field "{f}"</span></label>)}
        <label className="check"><input type="radio" name="where" checked={where === "none"} onChange={() => setWhere("none")} /> Invisible</label>
        <div className="row"><label className="check grow"><input type="radio" name="where" disabled={!place} checked={where === "box"} onChange={() => setWhere("box")} /> <span>In a box on the page{place && ` ${t.state.pages.findIndex((x) => x.uid === place.page) + 1}`}</span></label><Btn small label={place ? "Draw it again…" : "Draw the box…"} onClick={draw} /></div>
        {visible && images.length > 0 && <label className="row"><span className="grow">Picture beside the text</span><select value={image} onChange={(e) => setImage(e.target.value)}><option value="">None</option>{images.map((s, i) => <option key={s.key} value={s.key}>Stored signature {i + 1}</option>)}</select></label>}
      </fieldset>
      <fieldset><legend>Certificate</legend>
        {file && <div className="grid2"><label>Password of <span className="clip" title={file}>{file.split(/[\\/]/).pop()}</span><input type="password" autoComplete="off" value={password} onChange={(e) => setPassword(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter" && !chosen) (e.preventDefault(), void load(file, password)); }} /></label><span className="row end"><Btn small label="Unlock" onClick={() => void load(file, password)} /></span></div>}
        {list === null ? <p role="status">Looking for certificates…</p> : list.length > 0 ? <select className="wide" aria-label="Certificate" value={id} onChange={(e) => setId(e.target.value)}>{list.map((c) => <option key={c.id} value={c.id} disabled={c.expired}>{c.name}, {c.selfSigned ? "made by the signer" : `issued by ${c.issuer}`}, {c.expired ? "expired" : "valid until"} {c.until}</option>)}</select> : !bad && <p className="muted">{file ? "Enter the password to use this file." : "Windows has no certificate of yours that can sign."}</p>}
        <div className="row wrapline">{file && <Btn small label="Certificates in Windows" onClick={() => { setFile(null); setPassword(""); void load(null, ""); }} />}<Btn small label="Use a file…" onClick={() => void choose()} /><Btn small label="Create one…" onClick={() => void create()} /></div>
        {chosen?.selfSigned && <small className="muted">Nobody else vouches for this certificate. Other people's programs will say that the signer is unknown until they decide to trust it.</small>}
      </fieldset>
      <div className="grid2"><label>Reason (optional)<input type="text" maxLength={200} value={reason} onChange={(e) => setReason(e.target.value)} /></label><label>Place (optional)<input type="text" maxLength={200} value={location} onChange={(e) => setLocation(e.target.value)} /></label></div>
      <p className="muted">The signature shows who signed and that nothing was changed since. Its time comes from the clock of this computer and proves nothing. Your document stays as it is; the signed one is a new file.</p>
      {bad && <p className="bad" role="alert">{bad}</p>}
      <Actions><button type="button" className="btn" disabled={busy} onClick={() => { draft = null; done(null); }}>Cancel</button><button className="btn primary" disabled={!chosen || busy}>Sign and save…</button></Actions>
    </form>
  );
};

const NewCert: Body = ({ p, done }) => {
  const [name, setName] = useState(""), [email, setEmail] = useState(""), [password, setPassword] = useState(""), [again, setAgain] = useState(""), [busy, setBusy] = useState(false);
  const wrong = !name.trim() ? "Enter your name." : password.length < 8 ? "Use at least 8 characters for the password." : password !== again ? "The two passwords are different." : "";
  const go = async (e: React.FormEvent) => {
    e.preventDefault();
    if (wrong || busy) return;
    let path = await pickSave({ title: "Save your certificate", defaultPath: `${p.folder}\\${name.trim().replace(/[\\/:*?"<>|]/g, "_")}.pfx`, filters: PFX });
    if (!path) return;
    if (!/\.(pfx|p12)$/i.test(path)) path += ".pfx";
    setBusy(true);
    try {
      await call("create_certificate", { path, name, email, password });
      done({ path, password });
    } catch (x) {
      fail(x);
      setBusy(false);
    }
  };
  return (
    <form onSubmit={go}>
      <h2>Create your own certificate</h2>
      <p>It proves that a document was not changed after signing. It does not prove who you are, because you made it yourself: other people's programs will show the signer as unknown. For contracts and authorities you usually need a certificate from a recognised issuer.</p>
      <div className="grid2">
        <label>Your name<input type="text" autoFocus maxLength={64} value={name} onChange={(e) => setName(e.target.value)} /></label>
        <label>E-mail (optional, visible to others)<input type="text" maxLength={128} value={email} onChange={(e) => setEmail(e.target.value)} /></label>
        <label>Password<input type="password" autoComplete="new-password" value={password} onChange={(e) => setPassword(e.target.value)} /></label>
        <label>Repeat it<input type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} /></label>
      </div>
      <p className="muted">Keep the file and the password safe. Whoever has both can sign in your name, and a lost password cannot be recovered. The certificate is valid for five years.</p>
      <p className={name || password ? "bad" : "muted"} role="status">{wrong}</p>
      <Actions><button type="button" className="btn" disabled={busy} onClick={() => done(null)}>Cancel</button><button className="btn primary" disabled={!!wrong || busy}>Save certificate…</button></Actions>
    </form>
  );
};

Object.assign(extraDialogs, { sign: Sign, newcert: NewCert });
const start = (t: Tab) => void ask("sign", { doc: t.id });
// Only Windows has the certificate functions this needs, so it is not offered elsewhere.
if (WINDOWS) {
  menuExtras.sign = start;
  const before = menuExtras.items;
  menuExtras.items = (t) => [...before(t), { label: "Sign with a certificate…", run: () => start(t) }];
}
