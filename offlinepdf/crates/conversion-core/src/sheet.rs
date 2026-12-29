//! Spreadsheets as values: reading, CSV, tables and new workbooks.
use crate::xml::esc;
use crate::{bad, markup, Result};
use calamine::{Data, Reader, SheetVisible};
use std::fmt::Write as _;
use std::io::Cursor;

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Num(f64),
    Bool(bool),
    /// how it reads, and Excel's day number
    Date(String, f64),
}
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<Cell>>,
}
const MAX_CELLS: usize = 20_000_000;

/// Visible sheets only: a hidden sheet should not turn up in a file that is passed on.
pub fn open(b: Vec<u8>) -> Result<Vec<Sheet>> {
    let e = bad("The spreadsheet could not be read");
    let mut w = calamine::open_workbook_auto_from_rs(Cursor::new(b)).map_err(|x| match x.to_string() {
        s if s.to_lowercase().contains("password") => "This spreadsheet is protected with a password. Remove it in the program that made it, then try again.".into(),
        s => e(&s),
    })?;
    let names: Vec<String> = w
        .sheets_metadata()
        .iter()
        .filter(|s| s.visible == SheetVisible::Visible)
        .map(|s| s.name.clone())
        .collect();
    let mut out = vec![];
    let mut cells = 0;
    for name in names {
        // Chart sheets have no cells.
        let Ok(r) = w.worksheet_range(&name) else {
            continue;
        };
        let Some((r1, c1)) = r.end() else {
            out.push(Sheet { name, rows: vec![] });
            continue;
        };
        cells += (r1 as usize + 1) * (c1 as usize + 1);
        if cells > MAX_CELLS {
            return Err("This spreadsheet is too large to convert.".into());
        }
        let rows = (0..=r1)
            .map(|y| {
                (0..=c1)
                    .map(|x| r.get_value((y, x)).map_or(Cell::Empty, cell))
                    .collect()
            })
            .collect();
        out.push(Sheet { name, rows });
    }
    if out.is_empty() {
        return Err("The spreadsheet has no visible sheets.".into());
    }
    Ok(out)
}
fn cell(d: &Data) -> Cell {
    match d {
        Data::Empty => Cell::Empty,
        Data::Int(i) => Cell::Num(*i as f64),
        Data::Float(f) => Cell::Num(*f),
        Data::Bool(b) => Cell::Bool(*b),
        Data::String(s) => Cell::Text(s.clone()),
        Data::DateTime(t) if t.is_duration() => {
            let s = (t.as_f64() * 86_400.0).round() as i64;
            Cell::Date(
                format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
                t.as_f64(),
            )
        }
        Data::DateTime(t) => {
            let (y, m, d, h, i, s, _) = t.to_ymd_hms_milli();
            let v = t.as_f64();
            let day = format!("{y:04}-{m:02}-{d:02}");
            let time = if s > 0 {
                format!("{h:02}:{i:02}:{s:02}")
            } else {
                format!("{h:02}:{i:02}")
            };
            Cell::Date(
                if v < 1.0 {
                    time
                } else if v.fract() == 0.0 {
                    day
                } else {
                    format!("{day} {time}")
                },
                v,
            )
        }
        o => Cell::Text(o.to_string()),
    }
}
fn show(c: &Cell) -> String {
    match c {
        Cell::Empty => String::new(),
        Cell::Text(s) | Cell::Date(s, _) => s.clone(),
        Cell::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        // 0.1 + 0.2 is shown as 0.3, as spreadsheets do.
        Cell::Num(v) if v.abs() < 1e15 && *v != 0.0 && v.abs() > 1e-9 => {
            let d = (14 - v.abs().log10().floor() as i32).clamp(0, 20) as usize;
            let s = format!("{v:.d$}");
            if s.contains('.') {
                s.trim_end_matches('0').trim_end_matches('.').into()
            } else {
                s
            }
        }
        Cell::Num(v) => v.to_string(),
    }
}
/// Numbers written the usual way become numbers. Anything ambiguous, such as 007 or 1.234,5, stays text.
pub fn guess(s: &str) -> Cell {
    let t = s.trim();
    if t.is_empty() {
        return Cell::Empty;
    }
    let digits = t.strip_prefix('-').unwrap_or(t);
    let (whole, frac) = digits
        .split_once('.')
        .map_or((digits, None), |(a, b)| (a, Some(b)));
    let plain = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
    let mut g = whole.split(',');
    let first = g.next().unwrap_or("");
    let grouped = whole.contains(',')
        && plain(first)
        && first.len() <= 3
        && g.all(|x| x.len() == 3 && plain(x));
    let zero = whole.len() > 1 && whole.starts_with('0');
    if (plain(whole) || grouped) && !zero && frac.is_none_or(plain) && digits.len() <= 15 {
        if let Ok(v) = t.replace(',', "").parse() {
            return Cell::Num(v);
        }
    }
    Cell::Text(s.into())
}

pub fn csv(s: &Sheet) -> String {
    // With this mark, Excel reads the file as UTF-8.
    let mut o = String::from("\u{feff}");
    for r in &s.rows {
        let v: Vec<String> = r
            .iter()
            .map(show)
            .map(|t| {
                if t.contains(['"', ',', '\n', '\r']) || t.starts_with(' ') || t.ends_with(' ') {
                    format!("\"{}\"", t.replace('"', "\"\""))
                } else {
                    t
                }
            })
            .collect();
        o.push_str(&v.join(","));
        o.push_str("\r\n");
    }
    o
}
pub fn from_csv(t: &str, name: &str) -> Vec<Sheet> {
    let t = t.trim_start_matches('\u{feff}');
    let head: String = t.lines().take(20).collect::<Vec<_>>().join("\n");
    let sep = [',', ';', '\t', '|']
        .into_iter()
        .max_by_key(|c| (head.matches(*c).count(), *c == ','))
        .unwrap_or(',');
    let (mut rows, mut row, mut f, mut quoted, mut was) =
        (vec![], vec![], String::new(), false, false);
    let mut it = t.chars().peekable();
    // Quoted values stay text, so codes such as "0012" survive.
    let end = |f: &mut String, was: &mut bool| {
        let s = std::mem::take(f);
        if std::mem::take(was) {
            Cell::Text(s)
        } else {
            guess(&s)
        }
    };
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                f.push('"')
            }
            '"' if quoted => quoted = false,
            '"' if f.is_empty() => {
                quoted = true;
                was = true
            }
            c if quoted => f.push(c),
            '\r' => {}
            '\n' => {
                row.push(end(&mut f, &mut was));
                rows.push(std::mem::take(&mut row))
            }
            c if c == sep => row.push(end(&mut f, &mut was)),
            c => f.push(c),
        }
    }
    if !f.is_empty() || !row.is_empty() {
        row.push(end(&mut f, &mut was));
        rows.push(row);
    }
    vec![Sheet {
        name: name.into(),
        rows,
    }]
}
pub fn html(v: &[Sheet], title: &str) -> String {
    let mut b = String::new();
    for s in v {
        if v.len() > 1 {
            let _ = write!(b, "<h2>{}</h2>", esc(&s.name));
        }
        b.push_str("<table>\n");
        let used = |r: &Vec<Cell>| r.iter().any(|c| *c != Cell::Empty);
        let width = s
            .rows
            .iter()
            .filter_map(|r| r.iter().rposition(|c| *c != Cell::Empty))
            .max()
            .map_or(0, |w| w + 1);
        let last = s.rows.iter().rposition(used).map_or(0, |r| r + 1);
        for r in &s.rows[..last] {
            b.push_str("<tr>");
            for i in 0..width {
                let c = r.get(i).unwrap_or(&Cell::Empty);
                let _ = write!(
                    b,
                    "<td{}>{}</td>",
                    if matches!(c, Cell::Num(_)) {
                        " class=\"n\""
                    } else {
                        ""
                    },
                    esc(&show(c)).replace('\n', "<br>")
                );
            }
            b.push_str("</tr>\n");
        }
        b.push_str("</table>\n");
    }
    markup::document(title, "body{max-width:none;font-size:9.5pt}td{min-width:1.5em}td.n{text-align:right;white-space:nowrap}h2{break-before:page}h2:first-child{break-before:auto}", &b)
}
pub fn xlsx(v: &[Sheet]) -> Result<Vec<u8>> {
    use rust_xlsxwriter::*;
    let e = |x: XlsxError| bad("The spreadsheet could not be written")(&x);
    let mut w = Workbook::new();
    let (day, time, both) = (
        Format::new().set_num_format("yyyy-mm-dd"),
        Format::new().set_num_format("[h]:mm:ss"),
        Format::new().set_num_format("yyyy-mm-dd hh:mm:ss"),
    );
    let mut taken = std::collections::HashSet::new();
    for (i, s) in v.iter().enumerate() {
        if s.rows.len() > 1_048_576 || s.rows.iter().any(|r| r.len() > 16_384) {
            return Err("The table is larger than an Excel sheet can be.".into());
        }
        let sh = w.add_worksheet();
        let clean: String = s
            .name
            .chars()
            .map(|c| if "[]:*?/\\".contains(c) { ' ' } else { c })
            .take(28)
            .collect::<String>()
            .trim()
            .trim_matches('\'')
            .into();
        let name = if clean.is_empty() || !taken.insert(clean.to_lowercase()) {
            format!("Sheet {}", i + 1)
        } else {
            clean
        };
        sh.set_name(&name).map_err(e)?;
        for (y, r) in s.rows.iter().enumerate() {
            for (x, c) in r.iter().enumerate() {
                let (y, x) = (y as u32, x as u16);
                match c {
                    Cell::Empty => continue,
                    // Written as text on purpose, also if it begins with "=".
                    Cell::Text(t) => {
                        sh.write_string(y, x, t.chars().take(32_767).collect::<String>())
                    }
                    Cell::Num(n) => sh.write_number(y, x, *n),
                    Cell::Bool(b) => sh.write_boolean(y, x, *b),
                    Cell::Date(t, n) => sh.write_number_with_format(
                        y,
                        x,
                        *n,
                        if !t.contains('-') {
                            &time
                        } else if n.fract() == 0.0 {
                            &day
                        } else {
                            &both
                        },
                    ),
                }
                .map_err(e)?;
            }
        }
        if s.rows.len() < 20_000 {
            sh.autofit();
        }
    }
    w.save_to_buffer().map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_are_recognised_carefully() {
        assert_eq!(
            [guess("1,234.50"), guess("-3"), guess("0.5")],
            [Cell::Num(1234.5), Cell::Num(-3.0), Cell::Num(0.5)]
        );
        for t in [
            "007",
            "1.234,5",
            "12,34",
            "1-2",
            "=1+1",
            "+49 30 1234",
            "12345678901234567",
        ] {
            assert_eq!(guess(t), Cell::Text(t.into()));
        }
        assert_eq!(
            [
                show(&Cell::Num(0.1 + 0.2)),
                show(&Cell::Num(1e6)),
                show(&Cell::Num(-2.5)),
                show(&Cell::Num(0.0))
            ],
            ["0.3", "1000000", "-2.5", "0"]
        );
    }
    #[test]
    fn csv_and_xlsx_round_trip() {
        let t = "Name;Wert\r\n\"Müller; \"\"A\"\"\";1.5\r\n\"0012\";\r\nதமிழ்;-3\r\n";
        let a = from_csv(t, "Liste/1");
        assert_eq!(
            a[0].rows[1],
            [Cell::Text("Müller; \"A\"".into()), Cell::Num(1.5)]
        );
        let b = open(xlsx(&a).unwrap()).unwrap();
        assert_eq!(b[0].name, "Liste 1");
        assert_eq!(b[0].rows, a[0].rows);
        assert_eq!(
            csv(&b[0]),
            "\u{feff}Name,Wert\r\n\"Müller; \"\"A\"\"\",1.5\r\n0012,\r\nதமிழ்,-3\r\n"
        );
    }
}
