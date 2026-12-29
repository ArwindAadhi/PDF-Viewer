// Measures speed in the release app. Usage: node bench.mjs start [runs] | open [rounds] | use
// start: from starting the program with a file to the first page. open: opening files in a running app. use: scrolling, search, memory, CPU.
import { launch, sleep, fixtures, root } from "./driver.mjs";
import { execFileSync } from "node:child_process";
import path from "node:path";
const [mode = "open", n = 10] = process.argv.slice(2);
export const pct = (v, p) => { const s = [...v].sort((a, b) => a - b); return Math.round(s[Math.min(s.length - 1, Math.ceil(s.length * p) - 1)]); };
const line = (name, v) => console.log(`${name.padEnd(44)} n=${String(v.length).padEnd(3)} P50 ${pct(v, 0.5)}  P95 ${pct(v, 0.95)}  max ${Math.round(Math.max(...v))}`);
const evict = (...f) => execFileSync("python", [path.join(root, "scripts/evict.py"), ...f]);
const last = (a) => a.page.evaluate(() => { const t = window.offlinepdf.timings.at(-1); return { start: t.start, opened: t.opened - t.start, first: t.first - t.start, sharp: t.sharp - t.start, at: performance.timeOrigin + t.first, nav: performance.timeOrigin, source: t.source }; });
const done = (a) => a.page.waitForFunction(() => window.offlinepdf.timings.at(-1)?.sharp, null, { timeout: 30000 });
const FILES = [["small text", "01_ordinary.pdf"], ["100 pages", "11_text_100p.pdf"], ["500 pages", "12_text_500p.pdf"], ["large scan 300 dpi", "16_scanned_300dpi.pdf"], ["110 MB", "03_huge_110mb.pdf"], ["complex vector", "14_complex_vector.pdf"], ["image-heavy", "15_image_heavy.pdf"], ["encrypted", "07_password_protected.pdf"], ["damaged table", "08_damaged_xref.pdf"], ["embedded fonts", "13_embedded_fonts.pdf"], ["mixed sizes", "17_mixed_sizes.pdf"]];

if (mode === "start") {
  for (const [name, keep] of [["start with a file, new profile", false], ["start with a file, used profile", true]]) {
    const total = [], ready = [];
    for (let i = 0; i < +n; i++) {
      const f = path.join(fixtures, "11_text_100p.pdf"), t0 = Date.now(), a = await launch({ name: "bench", port: 9360, args: [f], keepData: keep });
      await done(a); const t = await last(a); total.push(t.at - t0); ready.push(t.nav + t.start - t0); await a.close();
    }
    line(`${name}: open call`, ready); line(`${name}: first page`, total);
  }
}
if (mode === "open") {
  const a = await launch({ name: "bench", port: 9360 }); await sleep(1500);
  const out = {}, add = (k, v) => (out[k] ??= []).push(v);
  // The first document of a session is measured on its own (first-open.mjs).
  await a.open(a.file("01_ordinary.pdf", "warmup.pdf")); await done(a);
  for (let r = 0; r < +n; r++) for (const [name, f] of FILES) {
    // A new name every round: the app has never seen the file, and Windows has to read it from the disk.
    const file = a.file(f, `${r}-${f}`); evict(file);
    for (const k of ["cold", "warm"]) {
      await sleep(600); // the same rest before both, so that work after closing does not count
      const p = a.open(file);
      if (name === "encrypted") { await a.page.locator(".modal input").fill("offline123"); await a.page.evaluate(() => (window.__t = performance.now())); await a.page.keyboard.press("Enter"); }
      await p; await done(a); const t = await last(a);
      add(`${name} ${k}`, name === "encrypted" ? t.first + t.start - (await a.page.evaluate(() => window.__t)) : t.first); add(`~${name} ${k} sharp`, t.sharp);
      await sleep(120); await a.page.locator(".viewport").focus(); await a.page.keyboard.press("Control+w"); await sleep(150);
    }
  }
  for (const [name] of FILES) for (const k of ["cold", "warm"]) { line(`${name} ${k}: first picture`, out[`${name} ${k}`]); line(`${name} ${k}: complete page`, out[`~${name} ${k} sharp`]); }
  const all = (k) => FILES.flatMap(([x]) => out[`${x} ${k}`]); line("ALL cold", all("cold")); line("ALL warm", all("warm"));
  await a.close();
}
if (mode === "use") {
  const ids = (pid) => JSON.parse(execFileSync("powershell", ["-NoProfile", "-Command", `$all=Get-CimInstance Win32_Process|Select ProcessId,ParentProcessId; $s=@(${pid}); do{$c=$s.Count; $s=@($s+($all|?{$s -contains $_.ParentProcessId}|%{$_.ProcessId})|Select -Unique)}while($s.Count -gt $c); $p=Get-Process -Id $s; ConvertTo-Json @{app=[int]((Get-Process -Id ${pid}).PrivateMemorySize64/1MB); all=[int](($p|Measure PrivateMemorySize64 -Sum).Sum/1MB); cpu=($p|Measure CPU -Sum).Sum}`]).toString());
  const a = await launch({ name: "bench", port: 9360 }), { page } = a; await sleep(2500);
  const mem = (t) => { const m = ids(a.proc.pid); console.log(`${t.padEnd(44)} app ${m.app} MB, with web view ${m.all} MB, CPU ${m.cpu.toFixed(1)} s`); return m; };
  const x = mem("idle, nothing open"); await sleep(10000); const y = ids(a.proc.pid); console.log(`idle CPU over about 10 s: ${(y.cpu - x.cpu).toFixed(2)} s`);
  await a.open(a.file("12_text_500p.pdf")); await done(a); await sleep(800); mem("500 pages open");
  const next = []; for (let i = 1; i <= 40; i++) { next.push(await page.evaluate((i) => new Promise((ok) => { const t = performance.now(); window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true })); const look = () => { const c = document.querySelector(`.page[data-index="${i}"] canvas`); c && c.width > 50 && c.width !== 300 ? ok(performance.now() - t) : requestAnimationFrame(look); }; look(); }), i)); await sleep(120); } line("next page ms", next);
  await page.locator(".viewport").focus(); await page.keyboard.press("Home"); await sleep(400);
  const frames = await page.evaluate(() => new Promise((ok) => { const v = document.querySelector(".viewport"), out = []; let l = performance.now(), end = l + 6000; const f = (t) => { const now = performance.now(); out.push(now - l); l = now; v.scrollTop += 60; now < end ? requestAnimationFrame(f) : ok(out.slice(1)); }; requestAnimationFrame(f); })); line("frame time while scrolling ms", frames); console.log(`frames over 33 ms: ${frames.filter((f) => f > 33).length} of ${frames.length}`); mem("after scrolling for 6 s");
  let t = Date.now(); const id = (await a.tab()).id; await page.keyboard.press("Control+f"); await page.getByPlaceholder(/find|search/i).first().fill("uniqueword499"); await page.waitForFunction(() => { const s = window.offlinepdf.state(), x = s.tabs.find((t) => t.id === s.active).search; return x && x.done; }, null, { timeout: 20000 }); console.log(`search through 500 pages: ${Date.now() - t} ms`, id ? "" : "");
  for (const f of ["16_scanned_300dpi.pdf", "03_huge_110mb.pdf", "15_image_heavy.pdf", "14_complex_vector.pdf"]) { await a.open(a.file(f)); await done(a); for (let i = 0; i < 12; i++) { await page.locator(".viewport").focus(); await page.keyboard.press("ArrowRight"); await sleep(200); } } mem("five documents, 12 pages each looked at");
  await a.close();
}
