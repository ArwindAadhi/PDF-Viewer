"""Collects the licence texts of everything inside the app into frontend/public/licenses.txt. Run after changing dependencies."""
import collections, json, pathlib, subprocess
root = pathlib.Path(__file__).resolve().parent.parent
# One list for all versions: Windows, Mac and Android.
packages, used = {}, set()
for target in ["x86_64-pc-windows-msvc", "aarch64-apple-darwin", "aarch64-linux-android"]:
    meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target], cwd=root, capture_output=True, check=True).stdout)
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    packages |= {p["id"]: p for p in meta["packages"]}
    # What only builds the app or tests it is not part of it.
    seen, todo = set(), [i for i in meta["workspace_members"]]
    while todo:
        i = todo.pop()
        if i in seen: continue
        seen.add(i)
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    used |= seen
texts, rows, missing = collections.defaultdict(list), [], []
def add(name, lic, folder, url):
    rows.append(f"{name}  {lic}  {url or ''}")
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT"))]
    if not files: missing.append(f"{name}: {lic}")
    for f in files: texts[f.read_text("utf8", "replace").strip().replace("\r\n", "\n")].append(name)
for p in sorted((p for p in packages.values() if p["id"] in used and p["source"]), key=lambda p: p["name"]):
    add(f'{p["name"]} {p["version"]}', p["license"] or "see text", pathlib.Path(p["manifest_path"]).parent, p["repository"])
lock = json.loads((root / "package-lock.json").read_text("utf8"))["packages"]
for k, v in sorted(lock.items()):
    if k and not v.get("dev") and not v.get("optional"): add(f'{k.split("node_modules/")[-1]} {v["version"]}', v.get("license", "see text"), root / k, "")
for lib, name in [("pdfium", "PDFium"), ("qpdf", "qpdf"), ("pdfium-xfa", "PDFium for XFA forms, with V8")]:
    for f in sorted((root / "third-party" / lib).glob("*.[!h]*")): texts[f.read_text("utf8", "replace").strip()].append(f"{name}: {f.stem}")
# The Android version also contains these. The list comes from Gradle (configuration universalReleaseRuntimeClasspath).
android = root / "third-party/android"
for l in (android / "libraries.txt").read_text("utf8").split(): rows.append(f"{l}  Apache-2.0  (Android version)")
for f in sorted(android.glob("*).txt")): texts[f.read_text("utf8", "replace").strip().replace("\r\n", "\n")].append(f.stem)
rule = "\n\n" + "=" * 90 + "\n"
out = "OfflinePDF contains the open-source software listed here. Source code: see the address after each name.\n\nPDFium  BSD-3-Clause, Apache-2.0  https://pdfium.googlesource.com/pdfium\nqpdf 12.4.4  Apache-2.0  https://github.com/qpdf/qpdf\nThe Rust parts of PDFium for XFA forms: see forms/rust-library.html beside the program.\n" + "\n".join(rows)
out += rule + "These packages come without a licence file; the licence they name applies:\n" + "\n".join(missing)
for t, names in sorted(texts.items(), key=lambda x: x[1][0].lower()): out += rule + ", ".join(sorted(set(names))) + "\n\n" + t
to = root / "frontend/public/licenses.txt"; to.parent.mkdir(exist_ok=True); to.write_text(out + "\n", "utf8", newline="\n")
print(len(rows), "packages,", len(texts), "texts,", len(missing), "without a file,", to.stat().st_size // 1024, "KB")
