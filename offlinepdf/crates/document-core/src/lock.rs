//! Some programs write the password data of a file straight into its trailer. The PDF library only reads it from an object
//! of its own, so it is given one by a small addition at the end of the file, as the format provides for changes.

fn blank(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}
fn delimiter(c: u8) -> bool {
    blank(c) || b"()<>[]{}/%".contains(&c)
}
fn skip(b: &[u8], mut i: usize) -> usize {
    while let Some(&c) = b.get(i) {
        if c == b'%' {
            while b.get(i).is_some_and(|c| !matches!(c, 10 | 13)) {
                i += 1;
            }
        } else if blank(c) {
            i += 1;
        } else {
            break;
        }
    }
    i
}
/// End of the one item that starts here: a name, number, word, string, or a whole list or dictionary.
fn item(b: &[u8], start: usize) -> Option<usize> {
    let (mut i, mut open) = (start, 0usize);
    loop {
        i = skip(b, i);
        match *b.get(i)? {
            b'(' => {
                let mut depth = 0usize;
                loop {
                    match *b.get(i)? {
                        b'\\' => i += 1,
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    i += 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            b'<' if b.get(i + 1) == Some(&b'<') => {
                (open, i) = (open + 1, i + 2);
            }
            b'>' if b.get(i + 1) == Some(&b'>') => {
                (open, i) = (open.checked_sub(1)?, i + 2);
            }
            b'<' => i += b[i..].iter().position(|c| *c == b'>')? + 1,
            b'[' => (open, i) = (open + 1, i + 1),
            b']' => (open, i) = (open.checked_sub(1)?, i + 1),
            _ => {
                i += 1;
                while b.get(i).is_some_and(|c| !delimiter(*c)) {
                    i += 1;
                }
            }
        }
        if open == 0 {
            return Some(i);
        }
    }
}
/// Entries of the dictionary that starts here, as they are written.
fn entries(b: &[u8], at: usize) -> Option<Vec<(&[u8], &[u8])>> {
    let mut i = skip(b, at);
    if !b.get(i..)?.starts_with(b"<<") {
        return None;
    }
    i += 2;
    let mut v = vec![];
    loop {
        i = skip(b, i);
        if b.get(i..)?.starts_with(b">>") {
            return Some(v);
        }
        let key = i;
        i = item(b, i)?;
        let k = b[key..i].strip_prefix(b"/")?;
        i = skip(b, i);
        let from = i;
        i = item(b, i)?;
        // A reference consists of three items.
        let mut to = i;
        while b[from].is_ascii_digit() {
            let n = skip(b, to);
            if b.get(n).is_none_or(|c| matches!(c, b'/' | b'>')) {
                break;
            }
            to = item(b, n)?;
        }
        i = to;
        v.push((k, &b[from..to]));
    }
}
fn number(b: &[u8], at: usize) -> Option<(usize, usize)> {
    let from = skip(b, at);
    let n = b
        .get(from..)?
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .count();
    let v = std::str::from_utf8(&b[from..from + n]).ok()?.parse().ok()?;
    Some((v, from + n))
}

/// The file with its password data in an object of its own, or nothing if it needs no change.
pub fn separate(b: &[u8]) -> Option<Vec<u8>> {
    let end = b.windows(9).rposition(|w| w == b"startxref")?;
    let (table, _) = number(b, end + 9)?;
    let i = skip(b, table);
    let dict = if b.get(i..)?.starts_with(b"xref") {
        i + b[i..].windows(7).position(|w| w == b"trailer")? + 7
    } else {
        let (_, i) = number(b, i)?;
        let (_, i) = number(b, i)?;
        let i = skip(b, i);
        b.get(i..)?.starts_with(b"obj").then_some(i + 3)?
    };
    let all = entries(b, dict)?;
    let get = |k: &[u8]| all.iter().find(|e| e.0 == k).map(|e| e.1);
    let lock = get(b"Encrypt").filter(|v| v.starts_with(b"<<"))?;
    let (id, _) = number(get(b"Size")?, 0)?;
    let mut out = b.to_vec();
    out.extend(b"\n");
    let object = out.len();
    out.extend(format!("{id} 0 obj\n").bytes());
    out.extend(lock);
    out.extend(b"\nendobj\n");
    let start = out.len();
    out.extend(
        format!("xref\n{id} 1\n{object:010} 00000 n \ntrailer\n<</Size {}/Encrypt {id} 0 R/Prev {table}", id + 1)
            .bytes(),
    );
    for k in [&b"Root"[..], b"Info", b"ID"] {
        if let Some(v) = get(k) {
            out.extend([b"/", k, b" ", v].concat());
        }
    }
    out.extend(format!(">>\nstartxref\n{start}\n%%EOF\n").bytes());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn password_data_moves_into_an_object() {
        let f = b"%PDF-1.7\nxref\n0 1\n0000000000 65535 f \ntrailer\n<</Size 4/Root 1 0 R/ID[<00><01>]/Encrypt<</O(a\\)>>b(c))/CF<</A/B>>/P -4>>/Info 2 0 R>>\nstartxref\n9\n%%EOF";
        let o = separate(f).unwrap();
        let s = String::from_utf8(o[f.len()..].to_vec()).unwrap();
        assert!(s.starts_with("\n4 0 obj\n<</O(a\\)>>b(c))/CF<</A/B>>/P -4>>\nendobj\nxref\n4 1\n"));
        assert!(s.contains("/Size 5/Encrypt 4 0 R/Prev 9/Root 1 0 R/Info 2 0 R/ID [<00><01>]>>"));
        assert_eq!(separate(&o), None);
        for n in 0..f.len() {
            separate(&f[..n]);
        }
        for bad in [
            "startxref 0",
            "xref trailer <</Encrypt<<(\\",
            "startxref 99999999999999999999",
            "xref trailer<</Size 1/Encrypt<<>>)]>> startxref 0",
        ] {
            separate(bad.as_bytes());
        }
    }
}
