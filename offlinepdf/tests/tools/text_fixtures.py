"""Synthetic PDFs for changing existing text. Run with a Python that has PyMuPDF: text_fixtures.py <folder>
They embed parts of fonts installed on this PC, so they are made anew each time and never stored in the repository."""
import sys, os, pathlib, pymupdf as fitz
out = pathlib.Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
F = pathlib.Path(os.environ["WINDIR"]) / "Fonts"
A4 = (595, 842)
LOREM = ["The quick brown fox jumps over the lazy dog while the river", "flows past the old mill and carries leaves towards the sea,", "where small boats wait for the evening tide to lift them up", "and take them home again."]

def raw(name, objects):
    s, at = b"%PDF-1.7\n", []
    for i, o in enumerate(objects):
        at.append(len(s)); s += b"%d 0 obj\n" % (i + 1) + (o if isinstance(o, bytes) else o.encode("latin1")) + b"\nendobj\n"
    x = len(s)
    s += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1) + b"".join(b"%010d 00000 n \n" % a for a in at)
    s += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objects) + 1, x)
    (out / name).write_bytes(s)
def stream(d, extra=""):
    d = d.encode("latin1"); return b"<< /Length %d %s >>\nstream\n" % (len(d), extra.encode()) + d + b"\nendstream"
FONTS = "/Font << /F1 5 0 R /F2 6 0 R /F3 7 0 R /F4 8 0 R >>"
def std(name, content, page="", extra=(), res=""):
    raw(name, ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << {FONTS} {res} >> {page} >>", stream(content),
        *[f"<< /Type /Font /Subtype /Type1 /BaseFont /{f} /Encoding /WinAnsiEncoding >>" for f in ("Helvetica", "Times-BoldItalic", "Courier", "Times-Roman")], *extra])

std("standard.pdf", "q 0.9 0.95 1 rg 40 700 515 100 re f Q BT 0.8 0.1 0.1 rg /F1 14 Tf 60 760 Td (Invoice number 1234 is due) Tj 0 -24 Td 0 0 0.6 rg /F2 12 Tf [(W) 80 (arm greetings fr) 10 (om Pondicherry)] TJ T* /F3 10 Tf 0 g 0 -20 Td (Total: 99.50) Tj ET\n"
    "BT /F4 11 Tf 13 TL 60 600 Td " + " ".join(f"({l}) Tj T*" for l in LOREM) + " ET\n0.5 w 60 500 m 500 500 l S\nBT /F4 11 Tf 60 480 Td (Text below the line stays.) Tj ET")
std("rotated.pdf", "BT /F1 14 Tf 0.866 0.5 -0.5 0.866 200 300 Tm (Slanted words here) Tj ET BT /F1 12 Tf 0 1 -1 0 100 200 Tm (Upward words here) Tj ET BT /F1 12 Tf 60 700 Td (Plain words here) Tj ET", "/Rotate 90 /CropBox [50 100 545 780]")
std("table.pdf", "0.5 w 60 700 100 20 re S 160 700 100 20 re S 260 700 100 20 re S 60 680 100 20 re S 160 680 100 20 re S 260 680 100 20 re S\nBT /F1 10 Tf 65 706 Td (Apples) Tj ET BT /F1 10 Tf 165 706 Td (Fresh) Tj ET BT /F1 10 Tf 335.54 706 Td (12.50) Tj ET\nBT /F1 10 Tf 65 686 Td (Pears) Tj ET BT /F1 10 Tf 165 686 Td (Ripe) Tj ET BT /F1 10 Tf 329.98 686 Td (145.75) Tj ET")
form = stream("BT /F1 12 Tf 0 0 1 rg 10 10 Td (Shared stamp text) Tj ET", "/Type /XObject /Subtype /Form /BBox [0 0 200 30] /Resources << /Font << /F1 5 0 R >> >>")
raw("shared.pdf", ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R 7 0 R] /Count 2 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /X 6 0 R >> >> >>",
    stream("q 1 0 0 1 60 700 cm /X Do Q q 1 0 0 1 60 600 cm /X Do Q BT /F1 12 Tf 60 500 Td (Own text) Tj ET"),
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>", form,
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /X 6 0 R >> >> >>"])

def fz(name, draw, subset=True, **save):
    d = fitz.open(); p = d.new_page(width=A4[0], height=A4[1]); draw(d, p)
    if subset: d.subset_fonts(fallback=False)
    d.save(out / name, garbage=3, deflate=True, **save)
def lines(p, y, rows, step, **k):
    for i, r in enumerate(rows): p.insert_text((60, y + i * step), r, **k)
def tt(d, p):
    p.insert_font("Cal", F / "calibri.ttf"); p.insert_font("CalB", F / "calibrib.ttf"); p.insert_font("Geo", F / "georgiai.ttf")
    lines(p, 80, ["Budget for March"], 0, fontname="CalB", fontsize=20, color=(0, .3, .6)); lines(p, 120, LOREM, 15, fontname="Cal", fontsize=12); lines(p, 240, ["Signed in Madurai"], 0, fontname="Geo", fontsize=12)
fz("truetype.pdf", tt)
fz("truetype_full.pdf", tt, subset=False)
def cff(d, p):
    for n, k in (("helv", "NHelv"), ("tiro", "NTime")): p.insert_font(k, fontbuffer=fitz.Font(n).buffer)
    lines(p, 80, ["Meeting on Tuesday"], 0, fontname="NHelv", fontsize=16); lines(p, 120, LOREM, 14, fontname="NTime", fontsize=11)
fz("cff.pdf", cff)
def simple(d, p):
    p.insert_font("Ver", F / "verdana.ttf", set_simple=True); lines(p, 80, ["Simple encoded words", "Second row"], 20, fontname="Ver", fontsize=12)
fz("simple.pdf", simple, subset=False)
def indic(d, p):
    p.insert_htmlbox((60, 60, 500, 300), "<p style='font-size:16px'>தமிழ் மொழி அழகு</p><p style='font-size:16px'>हिन्दी भाषा सुंदर है</p><p>English after</p>")
fz("indic.pdf", indic, subset=False)
def scan(d, p):
    q = fitz.open(); s = q.new_page(width=300, height=200); s.insert_text((20, 60), "Printed words"); p.insert_image((50, 50, 550, 400), pixmap=s.get_pixmap(dpi=150))
fz("scan.pdf", scan)
fz("locked.pdf", tt, encryption=fitz.PDF_ENCRYPT_AES_256, user_pw="open", owner_pw="own", permissions=fitz.PDF_PERM_PRINT)
fz("locked_editable.pdf", tt, encryption=fitz.PDF_ENCRYPT_AES_256, user_pw="open", owner_pw="own", permissions=fitz.PDF_PERM_PRINT | fitz.PDF_PERM_MODIFY)
print(len(list(out.glob("*.pdf"))), "files")
