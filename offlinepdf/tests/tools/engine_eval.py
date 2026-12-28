"""PDFium vs MuPDF, one engine per process: engine_eval.py ENGINE DIR -> JSON. First-page render at 1.5x, all-text extraction, memory."""
import sys, os, json, time, statistics as st, psutil
eng, d = sys.argv[1:3]; N = 15; pc = time.perf_counter; proc = psutil.Process(); res = {}
if eng == "mupdf":
    import pymupdf; pymupdf.TOOLS.mupdf_display_errors(False)
    def op(p):
        x = pymupdf.open(p); 
        if x.needs_pass: x.authenticate("secret") or x.authenticate("password") or x.authenticate("test")
        return x
    def rend(x, i): return x[i].get_pixmap(matrix=pymupdf.Matrix(1.5, 1.5))
    def text(x, n): return sum(len(x[i].get_text()) for i in range(n))
else:
    import pypdfium2 as pdfium
    def op(p):
        for pw in (None, "secret", "password", "test"):
            try: return pdfium.PdfDocument(p, password=pw)
            except pdfium.PdfiumError as e: err = e
        raise err
    def rend(x, i): return x[i].render(scale=1.5)
    def text(x, n): return sum(len(x[i].get_textpage().get_text_range()) for i in range(n))
for f in sorted(os.listdir(d)):
    if not f.endswith(".pdf"): continue
    try:
        o, r = [], []
        for _ in range(N):
            t = pc(); x = op(os.path.join(d, f)); o.append(pc() - t); t = pc(); rend(x, 0); r.append(pc() - t)
            if _ < N - 1: x.close()
        n = min(len(x), 100); t = pc(); c = text(x, n); tt = pc() - t
        res[f] = dict(open_ms=round(st.median(o)*1e3, 2), page1_ms=round(st.median(r)*1e3, 2), page1_max=round(max(r)*1e3, 2), text_ms=round(tt*1e3, 1), text_pages=n, chars=c)
        x.close()
    except Exception as e: res[f] = dict(error=repr(e)[:150])
res["_peak_mb"] = round(proc.memory_info().peak_wset / 1048576); print(json.dumps(res))
