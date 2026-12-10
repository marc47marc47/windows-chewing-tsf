//! Domain phrase files: `phrase,bopomofo,weight` per line.
//!
//! ```text
//! # comment
//! 所有權,ㄙㄨㄛˇ ㄧㄡˇ ㄑㄩㄢˊ,1.0
//! 借用,ㄐㄧㄝˋ ㄩㄥˋ
//! ```
//!
//! The weight is optional (default 0.8) and is clamped to 0..=1 by the session dictionary.

/// Default weight of a phrase that has no explicit weight column.
pub const DEFAULT_DOMAIN_WEIGHT: f64 = 0.8;

/// Parse the text of a domain phrase file into `(bopomofo, phrase, weight)` tuples, ready for
/// [`Editor::set_domain_phrases`](super::Editor::set_domain_phrases). Blank lines, `#` comments
/// and malformed lines are skipped.
pub fn parse_domain_phrases(text: &str) -> Vec<(String, String, f64)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut cols = line.split(',').map(str::trim);
        let (Some(phrase), Some(bopomofo)) = (cols.next(), cols.next()) else {
            continue;
        };
        if phrase.is_empty() || bopomofo.is_empty() {
            continue;
        }
        let weight = cols
            .next()
            .and_then(|w| w.parse::<f64>().ok())
            .unwrap_or(DEFAULT_DOMAIN_WEIGHT);
        out.push((bopomofo.to_string(), phrase.to_string(), weight));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_columns_comments_and_defaults() {
        let text = "\u{feff}# rust\n\n所有權,ㄙㄨㄛˇ ㄧㄡˇ ㄑㄩㄢˊ,1.0\n借用, ㄐㄧㄝˋ ㄩㄥˋ \nbad\n空,\n";
        let got = parse_domain_phrases(text);
        assert_eq!(
            got,
            vec![
                ("ㄙㄨㄛˇ ㄧㄡˇ ㄑㄩㄢˊ".to_string(), "所有權".to_string(), 1.0),
                ("ㄐㄧㄝˋ ㄩㄥˋ".to_string(), "借用".to_string(), DEFAULT_DOMAIN_WEIGHT),
            ]
        );
    }
}
