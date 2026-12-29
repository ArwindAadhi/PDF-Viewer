"""Writes calc.pdf: a dynamic form in one piece, with a calculation, a question and rows that can be added."""
import pathlib
def field(name, x, y, w, ui, extra=""):
    return f'<field name="{name}" x="{x}pt" y="{y}pt" w="{w}pt" h="22pt"><ui>{ui}</ui><font typeface="Arial" size="11pt"/><border><edge thickness="0.5pt"/></border>{extra}</field>'
def button(name, x, y, text, script):
    return field(name, x, y, 90, "<button/>", f'<caption><value><text>{text}</text></value></caption><event activity="click"><script contentType="application/x-javascript">{script}</script></event>')
number, words = "<numericEdit/>", "<textEdit/>"
rows = "".join(field(n, x, 4, 150, words) for n, x in [("Item", 40), ("Note", 200)])
xdp = f'''<xdp:xdp xmlns:xdp="http://ns.adobe.com/xdp/"><template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform name="form1" layout="tb" locale="en_US">
<pageSet><pageArea name="Page1" id="Page1"><contentArea x="0pt" y="0pt" w="400pt" h="300pt"/><medium stock="custom" short="300pt" long="400pt" orientation="landscape"/></pageArea></pageSet>
<subform name="Top" w="400pt" h="110pt">{field("A", 40, 30, 80, number, '<value><integer/></value>')}{field("B", 140, 30, 80, number, '<value><integer/></value>')}{field("Sum", 240, 30, 80, number, '<value><integer/></value><calculate override="disabled"><script contentType="application/x-javascript">A.rawValue + B.rawValue</script></calculate>')}
{button("Clear", 40, 70, "Clear", 'if (xfa.host.messageBox("Clear the numbers?", "Form", 2, 2) == 4) { A.rawValue = null; B.rawValue = null; }')}{button("Add", 140, 70, "Add a row", '_Row.addInstance(1);')}
{field("Agree", 240, 70, 80, '<checkButton><border><edge/></border></checkButton>', '<items><text>yes</text><text>no</text></items><value><text>no</text></value>')}</subform>
<subform name="Row" w="400pt" h="30pt"><occur min="1" max="50"/>{rows}</subform>
</subform></template><config xmlns="http://www.xfa.org/schema/xci/3.0/"><present><pdf><interactive>1</interactive></pdf></present><acrobat><acrobat7><dynamicRender>required</dynamicRender></acrobat7></acrobat></config><xfa:datasets xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/"><xfa:data/></xfa:datasets></xdp:xdp>'''.encode()
objects = [b"<< /Type /Catalog /Pages 2 0 R /NeedsRendering true /AcroForm << /Fields [] /XFA 4 0 R >> >>", b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>", b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] /Resources << >> >>", b"<< /Length %d >>\nstream\n%s\nendstream" % (len(xdp), xdp)]
out, at = b"%PDF-1.7\n", []
for i, o in enumerate(objects): at.append(len(out)); out += b"%d 0 obj\n%s\nendobj\n" % (i + 1, o)
start = len(out); out += b"xref\n0 5\n0000000000 65535 f \n" + b"".join(b"%010d 00000 n \n" % a for a in at) + b"trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % start
pathlib.Path(__file__).with_name("calc.pdf").write_bytes(out)
