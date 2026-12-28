"""Synthetic benchmark documents (dev-only; uses PyMuPDF, never shipped). Usage: make_fixtures.py OUTDIR"""
import sys, os, math, random
import numpy as np, pymupdf
out = sys.argv[1]; os.makedirs(out, exist_ok=True); random.seed(7); rng = np.random.default_rng(7)
WORDS = "river stone market window paper signal garden harbor copper violet engine morning letter bridge winter".split()
def para(n): return " ".join(random.choice(WORDS) for _ in range(n)).capitalize() + "."
def save(d, name, **k):
    p = os.path.join(out, name); d.save(p, garbage=3, deflate=True, **k); print(name, os.path.getsize(p) // 1024, "KB", len(d), "pages")
def text_doc(n, font=None):
    d = pymupdf.open(); toc = []
    for i in range(n):
        p = d.new_page(width=595, height=842)
        kw = dict(fontname="F0", fontfile=font) if font else {}
        p.insert_text((50, 60), f"Chapter {i+1}", fontsize=20, **kw)
        p.insert_textbox((50, 90, 545, 800), "\n\n".join(para(70) for _ in range(7)) + f"\nuniqueword{i+1}", fontsize=11, **kw)
        if i % 10 == 0: toc.append([1, f"Chapter {i+1}", i + 1])
    d.set_toc(toc); d.set_metadata({"title": f"Synthetic {n} pages", "author": "OfflinePDF tests"}); return d
save(text_doc(100), "11_text_100p.pdf"); save(text_doc(500), "12_text_500p.pdf")
save(text_doc(12, r"C:\Windows\Fonts\georgia.ttf"), "13_embedded_fonts.pdf")
d = pymupdf.open()
for k in range(3):
    p = d.new_page(width=842, height=595); s = p.new_shape()
    for i in range(12000):
        a = i * 0.05 + k; r = 20 + i * 0.02
        q = [pymupdf.Point(421 + r*math.cos(a+j), 297 + r*math.sin(a*1.3+j)) for j in (0, .4, .8, 1.2)]
        s.draw_bezier(*q); s.finish(color=(i % 255/255, .3, 1 - i % 255/255), width=.3)
    s.commit()
save(d, "14_complex_vector.pdf")
def photo(w, h):
    y, x = np.mgrid[0:h, 0:w]; f = rng.random(6) * .01 + .002
    a = np.stack([127 + 120*np.sin(x*f[2*i] + y*f[2*i+1]) for i in range(3)], -1) + rng.normal(0, 12, (h, w, 3))
    a = np.ascontiguousarray(a.clip(0, 255).astype(np.uint8)); return pymupdf.Pixmap(pymupdf.csRGB, w, h, a.tobytes(), False).tobytes("jpeg", jpg_quality=88)
d = pymupdf.open(); ph = [photo(1600, 1200) for _ in range(5)]
for i in range(20):
    p = d.new_page()
    for j in range(4): p.insert_image((40 + 260*(j % 2), 40 + 300*(j//2), 290 + 260*(j % 2), 320 + 300*(j//2)), stream=ph[(i + j) % 5])
save(d, "15_image_heavy.pdf")
src = text_doc(8); d = pymupdf.open()
for p in src:  # 300 dpi full-page colour scans, no text layer
    px = p.get_pixmap(dpi=300); a = np.frombuffer(px.samples, np.uint8).reshape(px.h, px.w, 3).astype(np.int16)
    a = np.ascontiguousarray((a - 8 + rng.integers(-6, 6, a.shape)).clip(0, 255).astype(np.uint8))
    d.new_page(width=595, height=842).insert_image((0, 0, 595, 842), stream=pymupdf.Pixmap(pymupdf.csRGB, px.w, px.h, a.tobytes(), False).tobytes("jpeg", jpg_quality=85))
save(d, "16_scanned_300dpi.pdf")
d = pymupdf.open()
for i, (w, h) in enumerate([(595, 842), (842, 595), (420, 595), (1191, 842), (612, 792), (300, 900), (2384, 3370), (200, 200)]):
    p = d.new_page(width=w, height=h); p.insert_text((20, 40), f"Page {i+1}: {w} x {h}", fontsize=14); p.set_rotation([0, 90, 180, 270][i % 4] if i > 3 else 0)
save(d, "17_mixed_sizes.pdf")
