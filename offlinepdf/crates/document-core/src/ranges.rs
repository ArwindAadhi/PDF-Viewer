//! Page range input such as "1-3, 5, 8-".
/// One-based input to zero-based indexes, in the order written.
pub fn parse(input: &str, pages: u32) -> Result<Vec<u32>, String> {
    let mut out = vec![];
    for part in input.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let num = |s: &str, d: u32| {
            if s.trim().is_empty() {
                Ok(d)
            } else {
                s.trim()
                    .parse::<u32>()
                    .map_err(|_| format!("\"{part}\" is not a page range."))
            }
        };
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (num(a, 1)?, num(b, pages)?),
            None => (num(part, 0)?, num(part, 0)?),
        };
        if a == 0 || b == 0 || a > pages || b > pages {
            return Err(format!("\"{part}\" is outside pages 1 to {pages}."));
        }
        if a <= b {
            out.extend(a - 1..b)
        } else {
            out.extend((b - 1..a).rev())
        }
    }
    if out.is_empty() {
        Err("Enter at least one page.".into())
    } else {
        Ok(out)
    }
}
/// Semicolon-separated groups, one output file each.
pub fn groups(input: &str, pages: u32) -> Result<Vec<Vec<u32>>, String> {
    input
        .split(';')
        .filter(|g| !g.trim().is_empty())
        .map(|g| parse(g, pages))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        assert_eq!(parse("1-3, 5", 9), Ok(vec![0, 1, 2, 4]));
        assert_eq!(parse("8-, -2, 3-1", 9), Ok(vec![7, 8, 0, 1, 2, 1, 0]));
        assert!(
            parse("0", 9).is_err()
                && parse("10", 9).is_err()
                && parse("x", 9).is_err()
                && parse(" ,", 9).is_err()
        );
        assert_eq!(groups("1-2; 3", 3), Ok(vec![vec![0, 1], vec![2]]));
    }
}
