// Copies for fast web view in the running app.
import { check, eq, finish, launch, ok } from "./driver.mjs";
import { signedPdf } from "./pdfs.mjs";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { root } from "./driver.mjs";
const a = await launch({ name: "web", port: 9366 }), { page } = a;
const p = (n) => path.join(a.dir, "files", n), qpdf = path.join(root, "src-tauri/native/qpdf/qpdf.exe");
const more = async (item) => { await page.getByRole("button", { name: "More", exact: true }).click(); await page.getByRole("menuitem", { name: item }).click(); };
const box = page.getByRole("dialog"), fast = (f, ...pw) => execFileSync(qpdf, ["--check-linearization", ...pw, f], { encoding: "utf8" });
const linear = (f) => fs.readFileSync(f).subarray(0, 1024).includes("/Linearized");

await check("a copy with an unsaved edit is arranged for the web; the original stays", async () => {
  const f = a.file("11_text_100p.pdf", "long.pdf"), was = fs.readFileSync(f); await a.open(f); await a.painted(); const t = await a.tab();
  await page.evaluate(([doc, uid]) => window.__TAURI_INTERNALS__.invoke("edit", { doc, op: { op: "delete", pages: [uid] } }), [t.id, t.state.pages[0].uid]);
  await more("Copy for fast web view…"); await a.shot("fast"); await a.answer(p("long web.pdf")); await box.getByRole("button", { name: "Save copy…" }).click(); await page.getByText("Saved a copy for fast web view").waitFor({ timeout: 20000 });
  ok(/no linearization errors/.test(fast(p("long web.pdf"))), "qpdf check"); ok(linear(p("long web.pdf")), "marker"); ok(was.equals(fs.readFileSync(f)), "original");
  await page.getByRole("button", { name: "Open", exact: true }).click(); await page.waitForFunction(() => window.offlinepdf.state().tabs.some((t) => t.name === "long web.pdf")); await a.painted(); eq((await a.tab()).state.pages.length, 99, "pages");
  await more("Signatures and contents…"); await box.getByText(/Arranged for fast web view/).waitFor(); await box.getByRole("button", { name: "Close", exact: true }).click();
  eq(fs.readdirSync(path.join(a.dir, "data/convert")).filter((x) => x.startsWith("job-")), [], "temporary files");
});
await check("a protected document keeps its password", async () => {
  const o = a.open(a.file("07_password_protected.pdf", "locked.pdf")); await box.getByLabel("Password", { exact: true }).fill("offline123"); await page.keyboard.press("Enter"); await o; await a.painted();
  await more("Copy for fast web view…"); await a.answer(p("locked web.pdf")); await box.getByRole("button", { name: "Save copy…" }).click(); await page.waitForFunction(() => !document.querySelector(".modal.fast"), null, { timeout: 20000 });
  ok(linear(p("locked web.pdf")), "marker"); let open = false; try { fast(p("locked web.pdf")); open = true; } catch { /* needs the password */ } ok(!open, "still protected");
});
await check("a signed document: asked first, nothing written on cancel, the signed original stays", async () => {
  const f = signedPdf(p("signed.pdf")), was = fs.readFileSync(f); await a.open(f); await a.painted(); const go = async () => { await a.answer(p("signed web.pdf")); await box.getByRole("button", { name: "Save copy…" }).click(); await page.getByText("The copy will not be signed").waitFor(); };
  await more("Copy for fast web view…"); await go(); await box.last().getByRole("button", { name: "Cancel" }).click(); await page.waitForTimeout(300); ok(!fs.existsSync(p("signed web.pdf")), "nothing written");
  await go(); await page.getByRole("button", { name: "Save without the signature" }).click(); await page.waitForFunction(() => !document.querySelector(".modal.fast"), null, { timeout: 20000 }); ok(linear(p("signed web.pdf")), "marker"); ok(!fs.readFileSync(p("signed web.pdf"), "latin1").includes("ByteRange"), "no signature left"); ok(was.equals(fs.readFileSync(f)), "original");
});
finish(a); await a.close();
