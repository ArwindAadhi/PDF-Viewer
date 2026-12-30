// Signing with a certificate in the running app. Every certificate is made by the test.
import { check, eq, finish, launch, ok, root } from "./driver.mjs";
import { writePdf } from "./pdfs.mjs";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
const a = await launch({ name: "sign", port: 9367 }), { page } = a;
const p = (n) => path.join(a.dir, "files", n), sha = (f) => fs.readFileSync(f).toString("latin1");
const more = async (item) => { await page.getByRole("button", { name: "More", exact: true }).click(); await page.getByRole("menuitem", { name: item }).click(); };
const box = page.getByRole("dialog"), done = () => page.waitForFunction(() => !document.querySelector(".modal.sign"), null, { timeout: 20000 });
const verdicts = async () => { await more("Signatures and contents…"); await box.locator(".sig").first().waitFor(); const v = await box.locator(".sig").allInnerTexts(); await box.getByRole("button", { name: "Close", exact: true }).click(); return v; };
const go = box.getByRole("button", { name: "Sign and save…" }), qpdf = (f) => execFileSync(path.join(root, "src-tauri/native/qpdf/qpdf.exe"), ["--check", f], { encoding: "utf8" });
const unlock = async (f, pw) => { await a.answer(f); await box.getByRole("button", { name: "Use a file…" }).click(); await box.getByLabel(/^Password of/).fill(pw); await box.getByRole("button", { name: "Unlock" }).click(); };

await check("make a certificate and sign invisibly; the original stays", async () => {
  const f = a.file("11_text_100p.pdf", "contract.pdf"), was = sha(f); await a.open(f); await a.painted(); await more("Sign with a certificate…"); ok(await go.isDisabled(), "needs a certificate"); await box.getByText("No certificates while testing.").waitFor();
  await box.getByRole("button", { name: "Create one…" }).click(); const n = page.locator(".modal.newcert"), save = n.getByRole("button", { name: "Save certificate…" }); await n.getByLabel("Your name").fill("Synthetic Tester"); await n.getByLabel("Password", { exact: true }).fill("test-secret"); await n.getByLabel("Repeat it").fill("other"); ok(await save.isDisabled(), "different passwords"); await n.getByLabel("Repeat it").fill("test-secret"); await a.shot("newcert"); await a.answer(p("me.pfx")); await save.click(); await n.waitFor({ state: "detached", timeout: 20000 });
  await box.getByText(/Nobody else vouches/).waitFor(); ok(/Synthetic Tester, made by the signer/.test(await box.getByLabel("Certificate", { exact: true }).innerText()), "offered"); await box.getByLabel("Reason (optional)").fill("Agreed"); await a.shot("sign"); await a.answer(p("signed.pdf")); await go.click(); await done();
  ok(was === sha(f), "original"); ok(sha(p("signed.pdf")).startsWith(was), "only added to"); ok(!sha(p("signed.pdf")).includes("test-secret"), "no password"); qpdf(p("signed.pdf"));
  await a.open(p("signed.pdf")); await a.painted(); const [v] = await verdicts(); ok(/^Unchanged since signing, signer not confirmed/.test(v) && /Synthetic Tester/.test(v) && /reason: Agreed/.test(v), v);
});
await check("a second, visible signature in a drawn box; the first stays valid", async () => {
  await more("Sign with a certificate…"); await box.getByLabel("Reason (optional)").fill("Seen"); await box.getByRole("button", { name: "Draw the box…" }).click(); await box.waitFor({ state: "detached" });
  const b = await page.locator('.page[data-index="0"]').boundingBox(), x = b.x + b.width * 0.5, y = Math.max(b.y, 0) + 260; await page.mouse.move(x, y); await page.mouse.down(); await page.mouse.move(x + 100, y + 40); await page.mouse.move(x + 240, y + 80); await page.mouse.up();
  await box.getByText("In a box on the page 1").waitFor(); eq(await box.getByLabel("Reason (optional)").inputValue(), "Seen", "kept"); eq((await a.tab()).state.dirty, false, "no annotation");
  await unlock(p("me.pfx"), "wrong"); await box.getByRole("alert").waitFor(); ok(await go.isDisabled(), "locked"); await box.getByLabel(/^Password of/).fill("test-secret"); await box.getByRole("button", { name: "Unlock" }).click(); await box.getByText(/Nobody else vouches/).waitFor();
  await a.answer(p("twice.pdf")); await go.click(); await done(); ok(sha(p("twice.pdf")).startsWith(sha(p("signed.pdf"))), "only added to"); qpdf(p("twice.pdf")); await a.open(p("twice.pdf")); await a.painted(); await page.waitForTimeout(500); await a.shot("signed");
  const v = await verdicts(); eq(v.length, 2); ok(/^Signed part unchanged, file extended later/.test(v[0]) && /^Unchanged since signing/.test(v[1]), v.join(" | "));
});
await check("a changed copy is recognised; an edited signed document asks first", async () => {
  const b = fs.readFileSync(p("twice.pdf")); const at = b.indexOf("endstream"); b[at - 20] ^= 1; fs.writeFileSync(p("changed.pdf"), b); await a.open(p("changed.pdf")); const v = await verdicts(); ok(v.every((t) => /^Not valid/.test(t)), v.join(" | "));
  await a.open(p("signed.pdf")); await a.painted(); const t = await a.tab(); await page.locator(".viewport").focus(); await page.keyboard.press("Control+r"); await page.waitForFunction((id) => window.offlinepdf.state().tabs.find((x) => x.id === id).state.dirty, t.id);
  await more("Sign with a certificate…"); await unlock(p("me.pfx"), "test-secret"); await box.getByText(/Nobody else vouches/).waitFor(); await a.answer(p("edited.pdf")); await go.click(); const c = page.locator(".modal.confirm"); await c.getByText("Earlier signatures will be lost").waitFor(); await c.getByRole("button", { name: "Cancel" }).click(); ok(!fs.existsSync(p("edited.pdf")), "nothing written");
  await a.answer(p("edited.pdf")); await go.click(); await c.getByRole("button", { name: "Sign without them" }).click(); await done(); await a.open(p("edited.pdf")); await a.painted(); const w = await verdicts(); eq(w.length, 1); ok(/^Unchanged since signing/.test(w[0]), w[0]);
});
await check("changing words in a signed document warns before the signature is lost", async () => {
  const was = sha(p("signed.pdf")); await a.open(p("twice.pdf")); await a.painted(); await page.getByRole("button", { name: "Edit text" }).click(); const b = page.locator('.page[data-index="0"] .tb').first(); await b.waitFor({ state: "attached" });
  const r = await b.evaluate((e) => { const r = e.getBoundingClientRect(); return [r.x + 20, r.y + r.height / 2]; }); await page.mouse.click(...r); await page.locator(".textinput").waitFor({ state: "attached" }); await page.waitForTimeout(100); await page.keyboard.type("New "); await page.waitForTimeout(300); await page.keyboard.press("Escape"); await page.waitForTimeout(200);
  await a.answer(p("text.pdf")); await page.keyboard.press("Control+s"); await page.getByRole("button", { name: "Save a copy" }).click(); const c = page.locator(".modal.confirm"); await c.waitFor(); ok(/signature/i.test(await c.innerText()), await c.innerText()); await page.keyboard.press("Escape"); await page.waitForTimeout(300);
  ok(!fs.existsSync(p("text.pdf")), "nothing written"); ok(was === sha(p("signed.pdf")), "original"); await page.keyboard.press("Control+z"); await page.keyboard.press("v"); await page.waitForTimeout(200); eq((await a.tab()).state.dirty, false, "undone");
});
await check("an empty signature field is offered and filled; damaged files are written anew", async () => {
  writePdf(p("form.pdf"), ["<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << >> /Annots [4 0 R] >>", "<< /Type /Annot /Subtype /Widget /FT /Sig /T (Customer) /Rect [40 100 240 160] /F 4 /P 3 0 R >>"]);
  await a.open(p("form.pdf")); await a.painted(); await more("Sign with a certificate…"); const r = box.getByLabel('In the signature field "Customer"'); await r.waitFor(); ok(await r.isChecked(), "chosen"); await unlock(p("me.pfx"), "test-secret"); await box.getByText(/Nobody else vouches/).waitFor(); await a.answer(p("form signed.pdf")); await go.click(); await done(); await a.open(p("form signed.pdf")); await a.painted(); await page.waitForTimeout(800); await a.shot("field"); const [v] = await verdicts(); ok(/^Unchanged since signing/.test(v), v);
  await a.open(a.file("08_damaged_xref.pdf", "damaged.pdf")); await a.painted(); await more("Sign with a certificate…"); await unlock(p("me.pfx"), "test-secret"); await box.getByText(/Nobody else vouches/).waitFor(); await a.answer(p("repaired signed.pdf")); await go.click(); await done(); qpdf(p("repaired signed.pdf"));
});
await check("passwords are nowhere on the disk", async () => {
  const all = []; const walk = (d) => { for (const f of fs.readdirSync(d, { withFileTypes: true })) { const q = path.join(d, f.name); if (f.isDirectory()) walk(q); else try { const b = fs.readFileSync(q); if (b.includes("test-secret") || b.includes(Buffer.from("test-secret", "utf16le"))) all.push(q); } catch { /* in use */ } } }; walk(a.dir); eq(all, []);
});
finish(a); await a.close();
