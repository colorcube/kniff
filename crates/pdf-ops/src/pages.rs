//! Page selections typed by people: "1-3, 5, 8-", "odd", "even", "last", "-2" (up to 2).

/// 0-based page indices (sorted, unique) for `spec` in a document of `count` pages.
pub fn parse_pages(spec: &str, count: usize) -> Result<Vec<usize>, String> {
    let mut out = Vec::new();
    for part in spec.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let lower = part.to_lowercase();
        match lower.as_str() {
            "odd" | "ungerade" => out.extend((0..count).step_by(2)),
            "even" | "gerade" => out.extend((1..count).step_by(2)),
            "last" | "letzte" => out.extend(count.checked_sub(1)),
            "all" | "alle" => out.extend(0..count),
            _ => {
                let bad = || format!("invalid page range: {part}");
                let num = |s: &str, default: usize| -> Result<usize, String> {
                    let s = s.trim();
                    if s.is_empty() { Ok(default) } else { s.parse::<usize>().map_err(|_| bad()) }
                };
                let (a, b) = match lower.split_once('-') {
                    Some((a, b)) => (num(a, 1)?, num(b, count)?),
                    None => {
                        let n = num(&lower, 0)?;
                        (n, n)
                    }
                };
                if a == 0 || b < a {
                    return Err(bad());
                }
                out.extend((a..=b.min(count)).map(|p| p - 1));
            }
        }
    }
    out.retain(|&p| p < count);
    out.sort_unstable();
    out.dedup();
    if out.is_empty() {
        return Err(format!("no pages selected: {spec}"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_pages("1-3, 5", 10).unwrap(), vec![0, 1, 2, 4]);
        assert_eq!(parse_pages("8-", 10).unwrap(), vec![7, 8, 9]);
        assert_eq!(parse_pages("-2", 10).unwrap(), vec![0, 1]);
        assert_eq!(parse_pages("odd", 5).unwrap(), vec![0, 2, 4]);
        assert_eq!(parse_pages("even", 5).unwrap(), vec![1, 3]);
        assert_eq!(parse_pages("last, 1", 5).unwrap(), vec![0, 4]);
        assert_eq!(parse_pages("3-100", 4).unwrap(), vec![2, 3]);
        assert!(parse_pages("0", 4).is_err());
        assert!(parse_pages("5-3", 9).is_err());
        assert!(parse_pages("x", 4).is_err());
        assert!(parse_pages("7", 4).is_err());
    }
}
