// XFA forms in the running app: filling in, calculations, questions, saving, protection of the original.
import { check, eq, finish, launch, ok, root } from "./driver.mjs";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
const a = await launch({ name: "xfa", port: 9368 }), { page } = a;
const p = (n) => path.join(a.dir, "files", n), sample = (n, to) => (fs.copyFileSync(path.join(root, "tests/xfa", n), p(to)), p(to));
const qpdf = (...args) => execFileSync(path.join(root, "src-tauri/native/qpdf/qpdf.exe"), args, { maxBuffer: 1 << 26 });
const view = page.locator(".xfa"), canvas = (i) => view.locator(`canvas[data-page="${i}"]`), settle = () => page.waitForTimeout(350);
const start = async (f) => { await a.open(f); await page.getByRole("button", { name: "Fill in the form…" }).click(); await page.waitForFunction(() => document.querySelector(".xfa canvas")?.dataset.drawn); await settle(); };
const click = async (x, y) => { const b = await canvas(0).boundingBox(), z = b.width / Number(await canvas(0).evaluate((c) => c.style.width.replace("px", "") / 1.25)); await page.mouse.click(b.x + x * z, b.y + y * z); };
const write = async (x, y, text) => { await click(x, y); await page.keyboard.type(text); await settle(); };
const data = (f) => { const t = qpdf("--qdf", "--stream-data=uncompress", f, "-").toString("utf8"), i = t.indexOf("<xfa:data>"); return t.slice(i, t.indexOf("</xfa:data>", i)); };
const picture = () => canvas(0).evaluate((c) => { let h = 0; for (const v of c.getContext("2d").getImageData(0, 0, c.width, c.height).data) h = (h * 31 + v) | 0; return h; });
const dialog = page.locator(".veil .modal").last();

await check("fill in, calculate, add rows, save and reopen; the original stays", async () => {
  const f = sample("calc.pdf", "calc.pdf"), was = fs.readFileSync(f); await start(f); await a.shot("xfa-empty"); await write(60, 40, "12"); await write(160, 40, "30"); await write(60, 125, "Ärger தமிழ்"); for (let i = 0; i < 8; i++) { await click(180, 80); await settle(); } eq(await view.locator("canvas").count(), 2, "second page"); await click(390, 290); await settle(); await a.shot("xfa-full"); const look = await picture();
  await a.answer(p("filled.pdf")); await view.getByRole("button", { name: "Save a copy…" }).click(); await page.locator(".toast").getByText("Saved the filled-in form").waitFor(); ok(was.equals(fs.readFileSync(f)), "original"); const d = data(p("filled.pdf")); ok(/<Sum>42<\/Sum>/.test(d) && d.includes("Ärger தமிழ்") && d.split("<Row>").length === 10, d); qpdf("--check", p("filled.pdf"));
  await view.getByRole("button", { name: "Close the form" }).click(); const u = page.getByRole("button", { name: "Do not save" }); await u.click(); await view.waitFor({ state: "detached" }); await start(p("filled.pdf")); await click(390, 290); await settle(); eq(await picture(), look, "same picture");
});
await check("questions of the form, undo, copy and leaving without changes", async () => {
  await click(60, 80); await dialog.getByText("Clear the numbers?").waitFor(); await a.shot("xfa-ask"); await dialog.getByRole("button", { name: "No" }).click(); await dialog.waitFor({ state: "detached" }); await settle(); const full = await picture(); await click(60, 80); await dialog.getByRole("button", { name: "Yes" }).click(); await dialog.waitFor({ state: "detached" }); await click(390, 290); await settle(); ok((await picture()) !== full, "cleared");
  await write(220, 125, "abc"); await page.keyboard.press("Control+z"); await page.keyboard.press("Control+z"); await page.keyboard.press("Control+z"); await settle(); await page.keyboard.type("xyz"); await page.keyboard.press("Backspace"); await page.keyboard.press("ArrowLeft"); await page.keyboard.type("-"); await a.answer(p("second.pdf")); await view.getByRole("button", { name: "Save a copy…" }).click(); await page.waitForTimeout(800); const d = data(p("second.pdf")); ok(d.includes("<Note>x-y</Note>"), d);
  await page.locator(".toast").getByRole("button", { name: "Open" }).last().click(); await page.getByRole("button", { name: "Do not save" }).click(); await page.waitForFunction(() => { const s = window.offlinepdf.state(); return s.tabs.find((t) => t.id === s.active)?.name === "second.pdf"; }); await page.getByRole("button", { name: "Fill in the form…" }).click(); await canvas(0).waitFor(); await settle(); await view.getByRole("button", { name: "Close the form" }).click(); await view.waitFor({ state: "detached" });
});
await check("a form behind a password stays protected", async () => {
  const f = p("locked.pdf"); qpdf("--encrypt", "--user-password=test", "--owner-password=test", "--bits=256", "--", sample("email_recommended.pdf", "mail.pdf"), f); void a.open(f).catch(() => undefined); const pw = page.getByRole("dialog").locator("input[type=password]"); await pw.fill("test"); await pw.press("Enter"); await page.getByRole("button", { name: "Fill in the form…" }).click(); await page.waitForFunction(() => document.querySelector(".xfa canvas")?.dataset.drawn); await write(150, 240, "Hello");
  await a.answer(p("locked filled.pdf")); await view.getByRole("button", { name: "Save a copy…" }).click(); await page.waitForTimeout(1000); let open = true; try { qpdf("--check", p("locked filled.pdf")); } catch { open = false; } ok(!open, "needs the password"); ok(qpdf("--password=test", "--qdf", "--stream-data=uncompress", p("locked filled.pdf"), "-").toString().includes("Hello</TextField1>"), "value");
  await view.getByRole("button", { name: "Close the form" }).click(); await page.getByRole("button", { name: "Do not save" }).click(); await view.waitFor({ state: "detached" });
});
await check("the helper ends with the form", async () => { await page.waitForTimeout(500); const n = execFileSync("powershell", ["-NoProfile", "-Command", "@(Get-CimInstance Win32_Process -Filter \"Name='offlinepdf.exe'\" | Where-Object { $_.CommandLine -like '*--xfa-form*' }).Count"]).toString().trim(); eq(n, "0"); });
finish(a); await a.close();
