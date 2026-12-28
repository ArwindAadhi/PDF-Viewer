// Small synthetic PDFs written by hand: a form, and a document with a (made-up) signature.
import fs from "node:fs";
export function writePdf(file, objects, root = 1) {
  let s = "%PDF-1.7\n"; const at = [];
  objects.forEach((o, i) => { at.push(s.length); s += `${i + 1} 0 obj\n${o}\nendobj\n`; });
  const x = s.length;
  s += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${at.map((a) => `${String(a).padStart(10, "0")} 00000 n \n`).join("")}trailer\n<< /Size ${objects.length + 1} /Root ${root} 0 R >>\nstartxref\n${x}\n%%EOF\n`;
  fs.writeFileSync(file, s, "latin1");
  return file;
}
const stream = (d, extra = "") => `<< /Length ${d.length} ${extra} >>\nstream\n${d}\nendstream`;
const form = (d, w, h) => stream(d, `/Type /XObject /Subtype /Form /BBox [0 0 ${w} ${h}] /Resources << /Font << /Helv 5 0 R >> >>`);
export const formPdf = (file) => writePdf(file, [
  "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [6 0 R 7 0 R 10 0 R] /DA (/Helv 12 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >> >>",
  "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
  "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Contents 4 0 R /Resources << /Font << /Helv 5 0 R >> >> /Annots [6 0 R 7 0 R 10 0 R] >>",
  stream("BT /Helv 14 Tf 40 360 Td (Test form) Tj ET"),
  "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
  "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /V (Old) /DA (/Helv 12 Tf 0 g) /Rect [40 300 240 324] /F 4 /P 3 0 R >>",
  "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /V /Off /AS /Off /Rect [40 260 56 276] /F 4 /P 3 0 R /AP << /N << /Ja 8 0 R /Off 9 0 R >> >> >>",
  form("0 0 1 rg 2 2 12 12 re f", 16, 16), form("", 16, 16),
  "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 131072 /T (size) /V (s) /Opt [[(s) (Small)] [(l) (Large)]] /DA (/Helv 12 Tf 0 g) /Rect [40 220 160 240] /F 4 /P 3 0 R >>",
]);
export const signedPdf = (file) => writePdf(file, [
  "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [6 0 R] /SigFlags 3 >> >>",
  "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
  "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Contents 4 0 R /Resources << /Font << /Helv 5 0 R >> >> /Annots [6 0 R] >>",
  stream("BT /Helv 14 Tf 40 360 Td (Signed page) Tj ET"),
  "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
  "<< /Type /Annot /Subtype /Widget /FT /Sig /T (sig) /V 8 0 R /Rect [40 100 200 140] /F 132 /P 3 0 R /AP << /N 7 0 R >> >>",
  form("1 0 0 rg 0 0 160 40 re f", 160, 40),
  "<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /ByteRange [0 0 0 0] /Contents <00> >>",
]);
