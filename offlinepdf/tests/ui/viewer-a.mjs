// Reading: navigation, zoom, layouts, search, selection.
import { check, eq, finish, launch, ok, sleep } from "./driver.mjs";
const a = await launch({ name: "va", port: 9341 }), { page } = a;
const view = async () => (await a.tab()).view;
const settle = () => sleep(350);
const f = a.file("11_text_100p.pdf");

await check("opens a PDF and shows its page count", async () => { await a.open(f); await a.painted(); eq((await a.tab()).state.pages.length, 100); await page.getByText("Page 1 of 100").waitFor(); });
await check("page box jumps; arrows and Home inside it do not turn pages (old bug 8)", async () => {
  await page.fill("#page-box", "42"); await page.press("#page-box", "Enter"); await settle();
  eq((await view()).page, 41); await a.painted(41);
  await page.focus("#page-box"); for (const k of ["ArrowLeft", "ArrowRight", "Home", "End"]) await page.keyboard.press(k);
  await settle(); eq((await view()).page, 41); await page.keyboard.press("Escape");
});
await check("zoom and side panel keep the page (old bug 7)", async () => {
  for (const k of ["Control+=", "Control+=", "Control+-", "F4", "F4", "Control+1", "Control+0", "Control+2"]) { await page.keyboard.press(k); await settle(); eq((await view()).page, 41, k); }
  await page.mouse.move(700, 400); await page.keyboard.down("Control"); for (let i = 0; i < 6; i++) { await page.mouse.wheel(0, -120); await sleep(40); } await page.keyboard.up("Control"); await settle();
  eq((await view()).page, 41, "wheel zoom"); ok((await view()).zoom > 1.5, "wheel should zoom in");
  await page.keyboard.press("Control+0"); await settle();
});
await check("keyboard navigation", async () => {
  await page.locator(".viewport").focus();
  await page.keyboard.press("ArrowRight"); await settle(); eq((await view()).page, 42);
  await page.keyboard.press("End"); await settle(); eq((await view()).page, 99); await page.keyboard.press("Home"); await settle(); eq((await view()).page, 0);
  await page.keyboard.press("Space"); await settle(); ok((await page.locator(".viewport").evaluate((e) => e.scrollTop)) > 300, "Space should scroll");
});
await check("two-page, cover and single-screen layouts", async () => {
  const pick = async (t) => { await page.getByRole("button", { name: "Page layout" }).click(); await page.getByRole("menuitemradio", { name: t }).click(); await settle(); };
  await page.keyboard.press("Home"); await pick("Two pages side by side");
  let row = await page.locator(".page").evaluateAll((p) => p.slice(0, 3).map((x) => [x.dataset.index, Math.round(x.getBoundingClientRect().top)]));
  ok(row[1][1] === row[2][1] && row[0][1] !== row[1][1], "cover stands alone, then pairs");
  await pick("First page is a cover"); row = await page.locator(".page").evaluateAll((p) => p.slice(0, 2).map((x) => Math.round(x.getBoundingClientRect().top))); eq(row[0], row[1], "pair");
  await pick("One page"); await pick("One screen at a time"); eq(await page.locator(".page").count(), 1); await page.keyboard.press("ArrowRight"); await settle(); eq(await page.locator(".page").getAttribute("data-index"), "1");
  await pick("Continuous scrolling"); eq((await view()).page, 1);
});
await check("search: count, next, wrap, case, whole word, list", async () => {
  await page.keyboard.press("Control+f"); await page.fill("#find", "uniqueword7"); await page.locator(".count", { hasText: "1 of 11" }).waitFor();
  await settle(); eq((await view()).page, 6); await page.keyboard.press("F3"); await settle(); eq((await view()).page, 69);
  await page.keyboard.press("Shift+F3"); await page.keyboard.press("Shift+F3"); await settle(); eq((await view()).page, 78, "wraps to the last match");
  await page.getByRole("button", { name: "Whole words" }).click(); await page.locator(".count", { hasText: "1 of 1" }).waitFor();
  await page.fill("#find", "UNIQUEWORD8"); await page.getByRole("button", { name: "Match case" }).click(); await page.locator(".count", { hasText: "No matches" }).waitFor();
  await page.getByRole("button", { name: "Match case" }).click(); await page.getByRole("button", { name: "Whole words" }).click();
  await page.fill("#find", "river stone"); await page.locator(".count", { hasText: / of \d+$/ }).waitFor(); await page.getByRole("button", { name: "List", exact: true }).click();
  await page.locator(".result mark").nth(5).waitFor({ state: "attached" }); const n0 = (await a.tab()).search.at; await page.locator(".result.now + .result").click(); eq((await a.tab()).search.at, n0 + 1); ok(await page.locator(".hit.now").count() > 0, "match is highlighted");
  await page.keyboard.press("Escape"); eq((await a.tab()).search, null);
});
/** Checks that dragging over the text on screen selects it, using the picture itself as the reference. */
async function dragText(index) {
  const c = page.locator(`.page[data-index="${index}"]`), cv = c.locator("canvas").first();
  const find = () => cv.evaluate((c) => {
    const o = new OffscreenCanvas(c.width, c.height), g = o.getContext("2d"); g.drawImage(c, 0, 0); const d = g.getImageData(0, 0, c.width, c.height).data;
    let b = [1e9, 1e9, 0, 0]; for (let y = 0; y < c.height; y++) for (let x = 0; x < c.width; x++) if (d[(y * c.width + x) * 4] < 140) b = [Math.min(b[0], x), Math.min(b[1], y), Math.max(b[2], x), Math.max(b[3], y)];
    const r = c.getBoundingClientRect(), k = r.width / c.width; return [r.left + b[0] * k, r.top + b[1] * k, r.left + b[2] * k, r.top + b[3] * k];
  });
  let ink = await find();
  const v = await page.locator(".viewport").boundingBox();
  if (ink[0] < v.x || ink[2] > v.x + v.width - 20 || ink[3] > v.y + v.height - 40) { // large page: bring its text into view
    await page.locator(".viewport").evaluate((e, [x, y]) => e.scrollBy(x, y), [(ink[0] + ink[2]) / 2 - v.x - v.width / 2, (ink[1] + ink[3]) / 2 - v.y - v.height / 2]);
    await sleep(400); ink = await find();
  }
  const tall = ink[3] - ink[1] > ink[2] - ink[0], mid = [(ink[0] + ink[2]) / 2, (ink[1] + ink[3]) / 2];
  const [p, q] = tall ? [[mid[0], ink[1] - 3], [mid[0], ink[3] + 3]] : [[ink[0] - 3, mid[1]], [ink[2] + 3, mid[1]]];
  await page.mouse.move(...p); await page.mouse.down(); await sleep(120); await page.mouse.move(...mid, { steps: 3 }); await page.mouse.move(...q, { steps: 4 }); await sleep(200); await page.mouse.move(q[0] + 1, q[1] + 1); await sleep(200); await page.mouse.up();
  await c.locator(".sel").first().waitFor({ state: "attached", timeout: 3000 }).catch(() => {});
  const s = await c.locator(".sel").evaluateAll((v) => v.map((x) => x.getBoundingClientRect()).reduce((b, r) => [Math.min(b[0], r.left), Math.min(b[1], r.top), Math.max(b[2], r.right), Math.max(b[3], r.bottom)], [1e9, 1e9, 0, 0]));
  return { ink, sel: s };
}
await check("text selection sits on the text in every page rotation (old bug 9)", async () => {
  await a.open(a.file("17_mixed_sizes.pdf")); await a.painted(); await page.keyboard.press("Control+1");
  for (const i of [0, 4, 5, 6, 7]) {
    await page.locator(".viewport").focus(); await page.fill("#page-box", String(i + 1)); await page.press("#page-box", "Enter"); await sleep(700); await a.painted(i); eq((await view()).page, i, "current page after a jump");
    const { ink, sel } = await dragText(i);
    for (let k = 0; k < 4; k++) ok(Math.abs(ink[k] - sel[k]) < 14, `page ${i + 1}: text ${ink.map(Math.round)} but selection ${sel.map(Math.round)}`);
await a.catchCopies(); await page.keyboard.press("Control+c"); await sleep(150); const t = await a.copied(); ok(t?.startsWith(`Page ${i + 1}: `), `copied ${JSON.stringify(t)}`);
  }
});
await check("password prompt: wrong, then right", async () => {
  const p = a.file("07_password_protected.pdf"); void a.open(p);
  await page.locator(".modal input").fill("nope"); await page.keyboard.press("Enter"); await page.getByText("did not work").waitFor();
  await page.locator(".modal input").fill("offline123"); await page.keyboard.press("Enter"); await a.painted(); ok((await a.tab()).encrypted, "marked as protected");
  ok(!JSON.stringify(await a.invoke("library")).includes("offline123"), "password must not be stored");
});
await check("damaged, missing and non-PDF files give clear messages", async () => {
  await a.open(a.file("08_damaged_xref.pdf")); await a.painted(); eq((await a.tab()).state.pages.length, 8);
  await a.open(a.dir + "\\files\\nothing.pdf"); await page.getByText("was not found").waitFor();
  const fs = await import("node:fs"); fs.writeFileSync(a.dir + "/files/fake.pdf", "%PDF-1.7 broken"); await a.open(a.dir + "\\files\\fake.pdf"); await page.getByText("too damaged to open").waitFor();
});
await a.shot("viewer-a"); finish(a); await a.close();
