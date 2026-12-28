// First open of a session, repeated with fresh profiles. Usage: node first-open.mjs [runs] [wait ms before opening] [fixture]
import { launch, sleep } from "./driver.mjs";
import { execFileSync } from "node:child_process";
const [runs = 6, wait = 0, fixture = "11_text_100p.pdf"] = process.argv.slice(2), first = [], sharp = [], keys = [];
for (let i = 0; i < +runs; i++) {
  const a = await launch({ name: "first", port: 9334 });
  if (i === 0) {
    const out = execFileSync("powershell", ["-NoProfile", "-Command", `(Get-CimInstance Win32_Process -Filter "ParentProcessId=${a.proc.pid}").CommandLine`]).toString();
    console.log("graphite switch reaches the browser:", out.includes("--disable-skia-graphite"));
  }
  await sleep(+wait);
  await a.open(a.file(fixture)); await a.painted();
  await a.page.keyboard.press("Control+1"); await sleep(500);
  const t = await a.page.evaluate(() => { const t = window.offlinepdf.timings.at(-1); return [t.first - t.start, t.sharp - t.start]; });
  first.push(Math.round(t[0])); sharp.push(Math.round(t[1])); keys.push((await a.tab()).view.fit === "page");
  await a.close();
}
const med = (v) => [...v].sort((a, b) => a - b)[v.length >> 1];
console.log(JSON.stringify({ fixture, runs: first.length, wait: +wait, first, medianFirst: med(first), medianSharp: med(sharp), keyArrived: keys }));
