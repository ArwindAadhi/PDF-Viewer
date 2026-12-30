//! Splits a content stream into operators and remembers where each one stands, so that a change can replace a few
//! bytes and leave all others exactly as they were. CMaps use the same notation and are read with it as well.
#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Num(f64),
    Str(Vec<u8>),
    Name(Vec<u8>),
    Arr(Vec<Tok>),
    Dict(Vec<(Vec<u8>, Tok)>),
    /// true, false, null
    Word(Vec<u8>),
}
impl Tok {
    pub fn num(&self) -> Option<f64> {
        match self {
            Tok::Num(v) => Some(*v),
            _ => None,
        }
    }
    pub fn name(&self) -> Option<&[u8]> {
        match self {
            Tok::Name(v) => Some(v),
            _ => None,
        }
    }
}
pub struct Op {
    pub name: Vec<u8>,
    pub args: Vec<Tok>,
    /// from the first operand to the end of the operator
    pub start: usize,
    pub end: usize,
}

fn space(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}
fn delim(c: u8) -> bool {
    matches!(
        c,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}
fn hex(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|v| v as u8)
}

struct Lexer<'a> {
    b: &'a [u8],
    i: usize,
}
enum Part {
    Value(Tok),
    Op(Vec<u8>),
    /// a closing bracket
    Close(u8),
}
const DEEP: usize = 32;

impl Lexer<'_> {
    fn skip(&mut self) {
        while let Some(&c) = self.b.get(self.i) {
            if c == b'%' {
                while self.b.get(self.i).is_some_and(|c| *c != 10 && *c != 13) {
                    self.i += 1;
                }
            } else if space(c) {
                self.i += 1;
            } else {
                break;
            }
        }
    }
    fn word(&mut self) -> &[u8] {
        let a = self.i;
        while self.b.get(self.i).is_some_and(|c| !space(*c) && !delim(*c)) {
            self.i += 1;
        }
        &self.b[a..self.i]
    }
    fn name(&mut self) -> Vec<u8> {
        self.i += 1;
        let w = self.word();
        let (mut out, mut k) = (vec![], 0);
        while k < w.len() {
            if let (b'#', Some(a), Some(b)) = (
                w[k],
                w.get(k + 1).and_then(|c| hex(*c)),
                w.get(k + 2).and_then(|c| hex(*c)),
            ) {
                out.push(a * 16 + b);
                k += 3;
            } else {
                out.push(w[k]);
                k += 1;
            }
        }
        out
    }
    fn literal(&mut self) -> Vec<u8> {
        self.i += 1;
        let (mut out, mut open) = (vec![], 1);
        while let Some(&c) = self.b.get(self.i) {
            self.i += 1;
            match c {
                b'(' => open += 1,
                b')' => {
                    open -= 1;
                    if open == 0 {
                        break;
                    }
                }
                b'\\' => {
                    let Some(&e) = self.b.get(self.i) else { break };
                    self.i += 1;
                    match e {
                        b'n' => out.push(10),
                        b'r' => out.push(13),
                        b't' => out.push(9),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut v = (e - b'0') as u32;
                            for _ in 0..2 {
                                match self.b.get(self.i) {
                                    Some(d @ b'0'..=b'7') => {
                                        v = v * 8 + (d - b'0') as u32;
                                        self.i += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push(v as u8);
                        }
                        13 => {
                            if self.b.get(self.i) == Some(&10) {
                                self.i += 1;
                            }
                        }
                        10 => {}
                        e => out.push(e),
                    }
                    continue;
                }
                13 => {
                    // Any line end inside a string counts as one line feed.
                    if self.b.get(self.i) == Some(&10) {
                        self.i += 1;
                    }
                    out.push(10);
                    continue;
                }
                _ => {}
            }
            out.push(c);
        }
        out
    }
    fn part(&mut self, depth: usize) -> Option<Part> {
        self.skip();
        let c = *self.b.get(self.i)?;
        Some(match c {
            b'/' => Part::Value(Tok::Name(self.name())),
            b'(' => Part::Value(Tok::Str(self.literal())),
            b'<' if self.b.get(self.i + 1) == Some(&b'<') => {
                self.i += 2;
                let (mut d, mut key) = (vec![], None);
                while let Some(p) = self.inner(depth) {
                    match (key.take(), p) {
                        (_, Part::Close(b'>')) => break,
                        (None, Part::Value(Tok::Name(k))) => key = Some(k),
                        (Some(k), Part::Value(v)) => d.push((k, v)),
                        _ => {}
                    }
                }
                Part::Value(Tok::Dict(d))
            }
            b'<' => {
                self.i += 1;
                let mut h = vec![];
                while let Some(&c) = self.b.get(self.i) {
                    self.i += 1;
                    if c == b'>' {
                        break;
                    }
                    h.extend(hex(c));
                }
                if h.len() % 2 == 1 {
                    h.push(0);
                }
                Part::Value(Tok::Str(
                    h.as_chunks::<2>()
                        .0
                        .iter()
                        .map(|p| p[0] * 16 + p[1])
                        .collect(),
                ))
            }
            b'>' if self.b.get(self.i + 1) == Some(&b'>') => {
                self.i += 2;
                Part::Close(b'>')
            }
            b'[' => {
                self.i += 1;
                let mut a = vec![];
                while let Some(p) = self.inner(depth) {
                    match p {
                        Part::Close(b']') => break,
                        Part::Value(v) => a.push(v),
                        _ => {}
                    }
                }
                Part::Value(Tok::Arr(a))
            }
            b']' | b'>' | b')' | b'{' | b'}' => {
                self.i += 1;
                Part::Close(c)
            }
            b'+' | b'-' | b'.' | b'0'..=b'9' => {
                let w = self.word();
                Part::Value(Tok::Num(number(w)))
            }
            _ => {
                let w = self.word().to_vec();
                match &w[..] {
                    b"true" | b"false" | b"null" => Part::Value(Tok::Word(w)),
                    _ => Part::Op(w),
                }
            }
        })
    }
    fn inner(&mut self, depth: usize) -> Option<Part> {
        if depth >= DEEP {
            self.i = self.b.len();
            return None;
        }
        self.part(depth + 1)
    }
    /// Moves behind the data of an inline picture; stands behind `ID` now.
    fn picture(&mut self) {
        self.i += 1;
        let from = self.i;
        while self.i + 2 <= self.b.len() {
            let at = self.i;
            let after = self.b.get(at + 2);
            if &self.b[at..at + 2] == b"EI"
                && (at == from || space(self.b[at - 1]))
                && after.is_none_or(|c| space(*c))
                // Picture data can contain these letters by chance, but not followed by plain text.
                && self.b[at + 2..].iter().take(12).all(|c| space(*c) || (32..127).contains(c))
            {
                self.i += 2;
                return;
            }
            self.i += 1;
        }
        self.i = self.b.len();
    }
}
fn number(w: &[u8]) -> f64 {
    let s: String = w.iter().map(|c| *c as char).collect();
    s.parse().unwrap_or_else(|_| {
        // Some programs write "--5" or "1.2-3".
        let neg = s.starts_with('-');
        let t = s.trim_start_matches(['-', '+']);
        let end = t
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(t.len());
        let v: f64 = t[..end].parse().unwrap_or(0.0);
        if neg {
            -v
        } else {
            v
        }
    })
}

pub fn ops(b: &[u8]) -> Vec<Op> {
    let mut l = Lexer { b, i: 0 };
    let (mut out, mut args, mut start) = (vec![], vec![], None);
    loop {
        l.skip();
        let at = l.i;
        let Some(p) = l.part(0) else { break };
        match p {
            Part::Value(v) => {
                start.get_or_insert(at);
                args.push(v);
            }
            Part::Op(name) => {
                if name == b"ID" {
                    l.picture();
                }
                out.push(Op {
                    name,
                    args: std::mem::take(&mut args),
                    start: start.take().unwrap_or(at),
                    end: l.i,
                });
            }
            Part::Close(_) => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_every_kind_of_operand_and_its_place() {
        let s = br"q /F#31 -1.5 Tf % note ) (
[(a\)\051\n(b)) -20 <4a4B5>] TJ /P <</MCID 3 /T [1 (x)]>> BDC BI /W 1 ID xxEIx EI Q";
        let o = ops(s);
        let names: Vec<_> = o
            .iter()
            .map(|o| String::from_utf8_lossy(&o.name).into_owned())
            .collect();
        assert_eq!(names, ["q", "Tf", "TJ", "BDC", "BI", "ID", "Q"]);
        assert_eq!(o[1].args, [Tok::Name(b"F1".to_vec()), Tok::Num(-1.5)]);
        assert_eq!(
            o[2].args[0],
            Tok::Arr(vec![
                Tok::Str(b"a))\n(b)".to_vec()),
                Tok::Num(-20.0),
                Tok::Str(b"JKP".to_vec())
            ])
        );
        assert_eq!(&s[o[1].start..o[1].end], b"/F#31 -1.5 Tf");
        assert!(matches!(&o[3].args[1], Tok::Dict(d) if d.len() == 2));
    }
    #[test]
    fn broken_input_ends() {
        for s in [
            &b"[[[[(((("[..],
            b"<<<<<<<<",
            b"<",
            b"/",
            b"(\\",
            b"BI ID",
            b">>]]",
        ] {
            ops(s);
        }
        ops(&b"[".repeat(100_000));
        ops(&b"<<".repeat(100_000));
    }
}
