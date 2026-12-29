// Signatures and contents, passwords and limits, repeated pages, smaller copies and differences in the running app.
import { check, eq, finish, launch, ok, sleep } from "./driver.mjs";
import { signedPdf, writePdf } from "./pdfs.mjs";
import fs from "node:fs";
import path from "node:path";
const a = await launch({ name: "in", port: 9356 }), { page } = a;
const p = (n) => path.join(a.dir, "files", n), tab = () => a.tab();
const more = async (item) => { await page.getByRole("button", { name: "More", exact: true }).click(); await page.getByRole("menuitem", { name: item }).click(); };
const box = page.getByRole("dialog"), close = () => box.getByRole("button", { name: "Close", exact: true }).click();
/** One page per text; each entry is a list of lines. */
const book = (file, pages) => writePdf(p(file), ["<< /Type /Catalog /Pages 2 0 R >>", `<< /Type /Pages /Kids [${pages.map((_, i) => `${4 + i * 2} 0 R`).join(" ")}] /Count ${pages.length} >>`, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
  ...pages.flatMap((t, i) => { const s = `BT /F 14 Tf 40 340 Td 20 TL ${t.map((l) => `(${l}) Tj T*`).join(" ")} ET`; return [`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Contents ${5 + i * 2} 0 R /Resources << /Font << /F 3 0 R >> >> >>`, `<< /Length ${s.length} >>\nstream\n${s}\nendstream`]; })]);

await check("contents: fonts, an attached file is saved, scripts are named, every page is drawn", async () => {
  const js = "app.alert(1)", data = "hello from inside";
  writePdf(p("full.pdf"), ["<< /Type /Catalog /Pages 2 0 R /OpenAction << /S /JavaScript /JS (app.alert(1)) >> /Names << /EmbeddedFiles << /Names [(a) 6 0 R] >> >> >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>", "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Contents 4 0 R /Resources << /Font << /F 5 0 R >> >> >>", "<< /Length 36 >>\nstream\nBT /F 14 Tf 40 340 Td (Page) Tj ET  \nendstream", "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>", "<< /Type /Filespec /UF (notes.txt) /EF << /F 7 0 R >> >>", `<< /Type /EmbeddedFile /Length ${data.length} >>\nstream\n${data}\nendstream`]);
  await a.open(p("full.pdf")); await a.painted(); await more("Signatures and contents…"); await box.getByText("What is in this document").waitFor(); const t = await box.innerText(); ok(/1 script\. OfflinePDF never runs/.test(t), t); ok(/1 not embedded/.test(t), t); ok(js, "");
  await a.answer(p("out.txt")); await box.getByRole("button", { name: "Save…" }).click(); await sleep(400); eq(fs.readFileSync(p("out.txt"), "utf8"), data);
  await box.getByRole("button", { name: "Check every page" }).click(); await box.getByText("Every page can be drawn.").waitFor(); await a.shot("inspect"); await close();
});
await check("a made-up signature is not shown as valid", async () => {
  await a.open(signedPdf(p("signed.pdf"))); await a.painted(); await more("Signatures and contents…"); await box.locator(".sig").waitFor(); const t = await box.locator(".sig").innerText(); ok(/Not valid|Could not be checked/.test(t), t); ok(!/^Valid/.test(t), t); await close();
});
await check("password and limits: saved, needed for opening, limits hold, owner can remove them", async () => {
  await a.open(book("plain.pdf", [["Secret report"], ["Second page"]])); await a.painted(); await more("Password and permissions…"); const go = box.getByRole("button", { name: "Save as…" });
  await box.getByLabel("Password for opening").fill("test-open"); await box.getByLabel("Repeat it").fill("other"); ok(await go.isDisabled(), "different passwords"); await box.getByLabel("Repeat it").fill("test-open"); await box.getByLabel("Changing the content").uncheck(); await box.getByLabel("Rearranging pages").uncheck(); ok(await go.isDisabled(), "limits without owner"); await box.getByLabel(/^Owner password/).fill("test-owner"); await a.shot("protect");
  await a.answer(p("locked.pdf")); await go.click(); await page.waitForFunction(() => { const s = window.offlinepdf.state(); return s.tabs.find((t) => t.id === s.active).encrypted; }); ok(!fs.readFileSync(p("locked.pdf"), "latin1").includes("Secret report"), "text is encrypted"); ok(fs.readFileSync(p("plain.pdf"), "latin1").includes("Secret report"), "original stays");
  await a.painted(); await page.locator(".viewport").focus(); await page.keyboard.press("Control+w"); await sleep(500); const opened = a.open(p("locked.pdf")); const pw = box.getByLabel("Password", { exact: true }); await pw.fill("wrong"); await page.keyboard.press("Enter"); await box.locator(".bad").waitFor(); await pw.fill("test-open"); await page.keyboard.press("Enter"); await opened; await a.painted();
  await more("Password and permissions…"); await a.answer(p("free.pdf")); await box.getByRole("button", { name: "Save without protection…" }).click(); await page.getByText(/does not allow changing its password/).waitFor(); ok(!fs.existsSync(p("free.pdf")), "refused"); await box.getByRole("button", { name: "Cancel" }).click();
  await page.locator(".viewport").focus(); await page.keyboard.press("Control+w"); await sleep(500); const again = a.open(p("locked.pdf")); await pw.fill("test-owner"); await page.keyboard.press("Enter"); await again; await a.painted(); await more("Password and permissions…"); await a.answer(p("free.pdf")); await box.getByRole("button", { name: "Save without protection…" }).click(); await box.waitFor({ state: "detached" }); eq((await tab()).encrypted, false); ok(fs.existsSync(p("free.pdf")), "written");
});
await check("repeated pages are found and deleted, undo brings them back", async () => {
  await a.open(book("twice.pdf", [["One"], ["Two"], ["One"], ["Three"], ["Two"], ["One"], ["One."]])); await a.painted(); await more("Find repeated pages…"); const del = box.getByRole("button", { name: "Delete 3 pages" }); await del.waitFor(); eq(await box.locator(".group").count(), 2, "groups");
  await box.getByLabel("Delete page 5").uncheck(); await sleep(500); await a.shot("repeated"); await box.getByRole("button", { name: "Delete 2 pages" }).click(); await box.waitFor({ state: "detached" }); eq((await tab()).state.pages.length, 5); await page.locator(".viewport").focus(); await page.keyboard.press("Control+z"); await sleep(300); eq((await tab()).state.pages.length, 7);
});
await check("a smaller copy of a scan; nothing is written when it would not be smaller", async () => {
  const f = a.file("16_scanned_300dpi.pdf", "scan.pdf"), was = fs.statSync(f).size; await a.open(f); await a.painted(); await more("Make a smaller copy…"); await a.answer(p("scan small.pdf")); await box.getByRole("button", { name: "Save copy…" }).click(); await page.getByText(/ became /).waitFor({ timeout: 30000 }); const now = fs.statSync(p("scan small.pdf")).size; ok(now * 2 < was, `${was} to ${now}`); eq(fs.statSync(f).size, was, "original"); console.log(`  ${was} to ${now} bytes`);
  await a.open(p("scan small.pdf")); await a.painted(); await more("Make a smaller copy…"); await box.getByRole("radio", { name: /Keep pictures/ }).check(); await a.answer(p("again.pdf")); await box.getByRole("button", { name: "Save copy…" }).click(); await page.getByText(/already stored tightly/).waitFor({ timeout: 30000 }); ok(!fs.existsSync(p("again.pdf")), "no copy");
});
await check("differences between two versions: changed words, a new and a missing page", async () => {
  const same = ["This page is the same", "in both versions"];
  await a.open(book("v1.pdf", [same, ["The price is ten euros", "and the color is red"], ["An old chapter about boats"], ["The end"]])); await a.painted(); book("v2.pdf", [["A brand new introduction for everybody"], same, ["The price is twelve euros", "and the color is red"], ["The end"]]);
  await more("Show differences…"); await a.answer(p("v2.pdf")); await box.getByRole("button", { name: "Choose a file…" }).click(); await box.getByText("3 pages with differences").waitFor(); const t = await box.getByRole("option").allInnerTexts(); eq(t, ["Page 1 is new", "Page 2, now 3: 1 text change", "Page 3 is missing"]);
  await box.getByRole("option").nth(1).click(); await page.waitForFunction(() => document.querySelectorAll(".diff .pagepic i").length === 2); await sleep(400); await a.shot("compare");
  // "ten" and "twelve" start after "The price is " at 14 points: 40 + 80.2 points from the left on a page 400 wide.
  const at = await page.evaluate(() => [...document.querySelectorAll(".diff .pagepic")].map((x) => { const b = x.getBoundingClientRect(), m = x.querySelector("i").getBoundingClientRect(); return [(m.left + 1 - b.left) / b.width * 400, b.width / b.height]; })); console.log("  marks", JSON.stringify(at));
  ok(at.every(([x, r]) => Math.abs(x - 118) < 5 && Math.abs(r - 1) < 0.01), "marks lie on the changed words"); await box.getByRole("button", { name: "Go to page 3" }).click(); await sleep(300); const s = await tab(); eq([s.name, s.view.page], ["v2.pdf", 2]);
});
finish(a); await a.close();
