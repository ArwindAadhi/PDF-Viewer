// Breaks down the time between "open" and the first painted page, first open of a session versus later ones.
import { launch, sleep } from "./driver.mjs";
const a = await launch({ name: "lat", port: 9332 });
for (const f of ["11_text_100p.pdf", "01_ordinary.pdf", "13_embedded_fonts.pdf"]) {
  const p = a.file(f);
  await a.page.evaluate(() => {
    performance.clearResourceTimings();
    const b = (window.__cib ??= window.createImageBitmap);
    window.__bm = [];
    window.createImageBitmap = async (x) => { const s = performance.now(); const r = await b(x); window.__bm.push([s, performance.now()]); return r; };
  });
  await a.open(p);
  await a.painted();
  await sleep(700);
  console.log(f, JSON.stringify(await a.page.evaluate(() => {
    const t = window.offlinepdf.timings.at(-1), r = (x) => Math.round(x - t.start);
    return { opened: r(t.opened), first: r(t.first), bitmaps: window.__bm.slice(0, 2).map((x) => x.map(r)), pages: performance.getEntriesByType("resource").filter((e) => e.name.includes("/page/")).slice(0, 2).map((e) => `${r(e.startTime)}-${r(e.responseStart)}-${r(e.responseEnd)}`) };
  })));
}
await a.close();
