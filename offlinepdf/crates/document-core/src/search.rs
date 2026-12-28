//! Text matching that ignores differences in whitespace and line breaks.
#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    pub match_case: bool,
    pub whole_word: bool,
}

fn fold(c: char, match_case: bool) -> char {
    if match_case {
        c
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

/// Folded characters with the index each came from; whitespace runs become one space.
fn normalize(chars: impl Iterator<Item = char>, match_case: bool) -> Vec<(char, u32)> {
    let mut out: Vec<(char, u32)> = vec![];
    for (i, c) in chars.enumerate() {
        if c.is_whitespace() || c == '\u{a0}' {
            if out.last().is_some_and(|l| l.0 != ' ') {
                out.push((' ', i as u32));
            }
        } else if c != '\u{ad}' {
            out.push((fold(c, match_case), i as u32));
        }
    }
    out
}

/// Matches as (start, end) character positions in `text`; end is exclusive.
pub fn find(text: &[char], query: &str, o: Options) -> Vec<(u32, u32)> {
    let mut q: Vec<char> = normalize(query.chars(), o.match_case)
        .into_iter()
        .map(|c| c.0)
        .collect();
    while q.last() == Some(&' ') {
        q.pop();
    }
    if q.is_empty() {
        return vec![];
    }
    let hay = normalize(text.iter().copied(), o.match_case);
    let word = |c: Option<&(char, u32)>| c.is_some_and(|c| c.0.is_alphanumeric() || c.0 == '_');
    let (mut out, mut i) = (vec![], 0);
    while i + q.len() <= hay.len() {
        let hit = hay[i..i + q.len()].iter().zip(&q).all(|(a, b)| a.0 == *b)
            && !(o.whole_word && ((i > 0 && word(hay.get(i - 1))) || word(hay.get(i + q.len()))));
        if hit {
            out.push((hay[i].1, hay[i + q.len() - 1].1 + 1));
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

/// One line of context and the match position inside it, in characters.
pub fn snippet(text: &[char], (a, b): (u32, u32)) -> (String, u32, u32) {
    let (a, b) = (a as usize, b as usize);
    let mut s = a.saturating_sub(36);
    while s > 0 && s < a && !text[s - 1].is_whitespace() {
        s += 1;
    }
    let e = (b + 60).min(text.len());
    let clean = |r: &[char]| {
        let mut o: Vec<char> = vec![];
        for c in r {
            let c = if c.is_whitespace() { ' ' } else { *c };
            if c != ' ' || o.last() != Some(&' ') {
                o.push(c);
            }
        }
        o
    };
    let (pre, hit, post) = (clean(&text[s..a]), clean(&text[a..b]), clean(&text[b..e]));
    let (x, y) = (pre.len() as u32, (pre.len() + hit.len()) as u32);
    (pre.into_iter().chain(hit).chain(post).collect(), x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(t: &str, q: &str, c: bool, w: bool) -> Vec<(u32, u32)> {
        find(
            &t.chars().collect::<Vec<_>>(),
            q,
            Options {
                match_case: c,
                whole_word: w,
            },
        )
    }
    #[test]
    fn case_words_and_line_breaks() {
        assert_eq!(
            f("The cat. Concat THE", "the", false, false),
            [(0, 3), (16, 19)]
        );
        assert_eq!(f("The cat. Concat THE", "the", true, false), []);
        assert_eq!(f("The cat. Concat", "cat", false, true), [(4, 7)]);
        assert_eq!(
            f("open\nsource  code", "open source code", false, false),
            [(0, 17)]
        );
        assert_eq!(f("aaaa", "aa", false, false), [(0, 2), (2, 4)]);
        assert_eq!(f("abc", "  ", false, false), []);
        assert_eq!(f("தமிழ் மொழி", "மொழி", false, false), [(6, 10)]);
        assert_eq!(f("co\u{ad}operate", "cooperate", false, false), [(0, 10)]);
    }
    #[test]
    fn snippet_marks_the_match() {
        let t: Vec<char> = "one two three\nfour needle five".chars().collect();
        let m = f("one two three\nfour needle five", "needle", false, false)[0];
        let (s, a, b) = snippet(&t, m);
        assert_eq!(
            (&s[a as usize..b as usize], s.contains("three four")),
            ("needle", true)
        );
    }
}
