//! Finds what differs between two documents: first which pages belong together, then the words that changed on them.
use serde::Serialize;
use similar::{Algorithm, DiffOp};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct PageIn {
    pub words: Vec<Word>,
    /// equal for pages that are the same
    pub key: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub from: u32,
    pub to: u32,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Same,
    Changed,
    Added,
    Removed,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    /// position in the first and second document
    pub a: Option<usize>,
    pub b: Option<usize>,
    pub kind: Kind,
    /// character ranges that are only in the first or only in the second page
    pub gone: Vec<[u32; 2]>,
    pub new: Vec<[u32; 2]>,
}

pub fn words(chars: &[char]) -> Vec<Word> {
    let mut v: Vec<Word> = vec![];
    let mut open = false;
    for (i, c) in chars.iter().enumerate() {
        if c.is_whitespace() || c.is_control() {
            open = false;
        } else if open {
            let w = v.last_mut().unwrap();
            w.text.push(*c);
            w.to = i as u32 + 1;
        } else {
            v.push(Word {
                text: c.to_string(),
                from: i as u32,
                to: i as u32 + 1,
            });
            open = true;
        }
    }
    v
}

/// Share of words two pages have in common, from 0 to 1.
fn alike(a: &PageIn, b: &PageIn) -> f32 {
    if a.words.is_empty() || b.words.is_empty() {
        // Two pages without text may well be versions of the same scan.
        return if a.words.is_empty() && b.words.is_empty() {
            0.3
        } else {
            0.0
        };
    }
    let mut n: HashMap<&str, i32> = HashMap::new();
    a.words
        .iter()
        .for_each(|w| *n.entry(&w.text).or_default() += 1);
    let same = b
        .words
        .iter()
        .filter(|w| {
            n.get_mut(w.text.as_str()).is_some_and(|c| {
                *c -= 1;
                *c >= 0
            })
        })
        .count();
    2.0 * same as f32 / (a.words.len() + b.words.len()) as f32
}

/// Pairs the pages of a changed stretch so that the most text stays together, without crossing.
fn pair(a: &[PageIn], b: &[PageIn]) -> Vec<(Option<usize>, Option<usize>)> {
    let (n, m) = (a.len(), b.len());
    if n * m > 40_000 {
        return (0..n.max(m))
            .map(|i| ((i < n).then_some(i), (i < m).then_some(i)))
            .collect();
    }
    let s: Vec<Vec<f32>> = a
        .iter()
        .map(|x| b.iter().map(|y| alike(x, y)).collect())
        .collect();
    let mut best = vec![vec![0f32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let take = if s[i][j] >= 0.3 {
                s[i][j] + best[i + 1][j + 1]
            } else {
                0.0
            };
            best[i][j] = take.max(best[i + 1][j]).max(best[i][j + 1]);
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < n || j < m {
        if i < n && j < m && s[i][j] >= 0.3 && best[i][j] == s[i][j] + best[i + 1][j + 1] {
            out.push((Some(i), Some(j)));
            (i, j) = (i + 1, j + 1);
        } else if i < n && (j == m || best[i][j] == best[i + 1][j]) {
            out.push((Some(i), None));
            i += 1;
        } else {
            out.push((None, Some(j)));
            j += 1;
        }
    }
    out
}

fn ranges(w: &[Word]) -> Option<[u32; 2]> {
    Some([w.first()?.from, w.last()?.to])
}

pub fn compare(a: &[PageIn], b: &[PageIn]) -> Vec<Row> {
    let (ka, kb): (Vec<_>, Vec<_>) = (
        a.iter().map(|p| &p.key).collect(),
        b.iter().map(|p| &p.key).collect(),
    );
    let limit = || Some(Instant::now() + Duration::from_secs(2));
    let mut pairs = vec![];
    // Pages at the edge of a changed stretch may arrive as separate additions and removals, so stretches are joined.
    let (mut fa, mut fb) = (0, 0);
    let flush = |pairs: &mut Vec<_>, ra: std::ops::Range<usize>, rb: std::ops::Range<usize>| {
        for (x, y) in pair(&a[ra.clone()], &b[rb.clone()]) {
            pairs.push((x.map(|x| x + ra.start), y.map(|y| y + rb.start), false));
        }
    };
    for op in similar::capture_diff_slices_deadline(Algorithm::Myers, &ka, &kb, limit()) {
        if let DiffOp::Equal {
            old_index,
            new_index,
            len,
        } = op
        {
            flush(&mut pairs, fa..old_index, fb..new_index);
            pairs.extend((0..len).map(|i| (Some(old_index + i), Some(new_index + i), true)));
            (fa, fb) = (old_index + len, new_index + len);
        }
    }
    flush(&mut pairs, fa..a.len(), fb..b.len());
    pairs
        .into_iter()
        .map(|(x, y, same)| {
            let mut r = Row {
                a: x,
                b: y,
                kind: Kind::Same,
                gone: vec![],
                new: vec![],
            };
            match (x, y) {
                (Some(_), None) => r.kind = Kind::Removed,
                (None, Some(_)) => r.kind = Kind::Added,
                (Some(x), Some(y)) if !same => {
                    let (p, q) = (&a[x].words, &b[y].words);
                    let (tp, tq): (Vec<_>, Vec<_>) = (
                        p.iter().map(|w| &w.text).collect(),
                        q.iter().map(|w| &w.text).collect(),
                    );
                    for op in
                        similar::capture_diff_slices_deadline(Algorithm::Myers, &tp, &tq, limit())
                    {
                        if !matches!(op, DiffOp::Equal { .. }) {
                            r.gone.extend(ranges(&p[op.old_range()]));
                            r.new.extend(ranges(&q[op.new_range()]));
                        }
                    }
                    if !(r.gone.is_empty() && r.new.is_empty()) {
                        r.kind = Kind::Changed;
                    }
                }
                _ => {}
            }
            r
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn page(t: &str) -> PageIn {
        PageIn {
            words: words(&t.chars().collect::<Vec<_>>()),
            key: t.into(),
        }
    }
    #[test]
    fn finds_inserted_removed_and_changed_pages() {
        let a = [
            "first page about apples and pears",
            "second page about trains",
            "third page about the weather today",
            "last page",
        ]
        .map(page);
        let b = [
            "first page about apples and pears",
            "a new chapter nobody expected",
            "third page about the climate today",
            "last page",
        ]
        .map(page);
        let r = compare(&a, &b);
        let k: Vec<_> = r.iter().map(|r| (r.a, r.b, r.kind)).collect();
        assert_eq!(k[0], (Some(0), Some(0), Kind::Same));
        assert!(
            k.contains(&(Some(1), None, Kind::Removed))
                && k.contains(&(None, Some(1), Kind::Added))
        );
        assert_eq!(k[3], (Some(2), Some(2), Kind::Changed));
        assert_eq!(k[4], (Some(3), Some(3), Kind::Same));
        // "weather" against "climate"
        assert_eq!(
            (r[3].gone.clone(), r[3].new.clone()),
            (vec![[21, 28]], vec![[21, 28]])
        );
    }
    #[test]
    fn large_and_empty_documents() {
        assert!(compare(&[], &[]).is_empty());
        assert_eq!(compare(&[], &[page("x")])[0].kind, Kind::Added);
        let a: Vec<_> = (0..1500)
            .map(|i| page(&format!("page number {i} of the old book")))
            .collect();
        let b: Vec<_> = (0..1500)
            .map(|i| page(&format!("page number {i} of the new book")))
            .collect();
        let t = Instant::now();
        assert!(compare(&a, &b)
            .iter()
            .all(|r| r.kind == Kind::Changed && r.a == r.b));
        assert!(t.elapsed().as_secs() < 10);
    }
}
