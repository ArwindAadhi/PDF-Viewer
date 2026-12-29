"""Checks that a PDFium library has every function the app loads: check-engine.py <library>. One missing function and no PDF opens."""
import pathlib, re, sys
root = pathlib.Path(__file__).resolve().parent.parent
lib = pathlib.Path(sys.argv[1]).read_bytes()
api = (root / "crates/pdf-engine/src/ffi.rs").read_text("utf8").split("\napi! {")[1]
names = [n for only, n in re.findall(r"^    (#\[cfg\(windows\)\]\s+)?(\w+): fn\(", api, re.M) if not only or sys.argv[1].endswith(".dll")]
missing = [n for n in names if not re.search(rb"\0_?" + n.encode() + rb"\0", lib)]
print(f"{len(names)} functions needed, missing: {', '.join(missing) or 'none'}")
sys.exit(bool(missing) or len(names) < 60)
