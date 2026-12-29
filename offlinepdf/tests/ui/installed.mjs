// The installed program: starts with a file, edits, saves a copy, reopens it and converts without extra engines.
import { check, eq, finish, launch, ok, sleep, fixtures } from "./driver.mjs";
import fs from "node:fs";
import path from "node:path";
const a = await launch({ name: "inst", port: 9364, args: [path.join(fixtures, "01_ordinary.pdf")] }), { page } = a;
await check("starts with a PDF and shows its first page", async () => { await a.painted(); eq((await a.tab()).state.pages.length, 12); });
await check("rotates a page, saves a copy and opens it again; the original stays", async () => {
  const src = path.join(fixtures, "01_ordinary.pdf"), before = fs.readFileSync(src), to = path.join(a.dir, "files", "copy.pdf");
  await page.getByRole("button", { name: /^Rotate .* right/i }).first().click(); await sleep(400); await a.answer(to); await page.locator(".viewport").focus(); await page.keyboard.press("Control+Shift+s"); await sleep(1500);
  ok(fs.existsSync(to), "copy written"); const t = await a.tab(); ok(t.path.endsWith("copy.pdf"), t.path); ok(t.state.pages[0].w > t.state.pages[0].h, "page is turned"); ok(before.equals(fs.readFileSync(src)), "original changed");
});
await check("searches", async () => { await page.keyboard.press("Control+f"); await page.getByPlaceholder(/find|search/i).first().fill("Deterministic"); await sleep(900); eq((await a.tab()).search.hits.length, 12); });
finish(a); await a.close();
