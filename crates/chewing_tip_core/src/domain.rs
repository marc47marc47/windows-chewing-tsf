//! Domain rules: pick a phrase pack (for example Rust terms) from the running application and
//! the text before the cursor.
//!
//! Rules live in `Dictionary\domains\domains.ini`:
//!
//! ```text
//! [rust]
//! exe = rustrover64.exe, rustrover.exe
//! keywords = fn_, impl_, cargo, crate, ::
//! threshold = 2
//! phrases = rust.csv
//! ```
//!
//! * `exe`: the domain is active in these programs (case-insensitive file name).
//! * `keywords`: comma separated; `_` stands for a space. The domain is active when at least
//!   `threshold` (default 2) *different* keywords appear in the text before the cursor.
//! * `phrases`: phrase file in the same folder (see [`chewing::editor::parse_domain_phrases`]).
//!
//! Nothing here reads or stores user text: callers pass a transient slice and keep only the
//! returned rule name.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Default number of distinct keywords needed to activate a domain by text.
pub const DEFAULT_THRESHOLD: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainRule {
    pub name: String,
    /// Lower-case program file names that activate the domain on their own.
    pub exes: Vec<String>,
    pub keywords: Vec<String>,
    pub threshold: usize,
    pub phrases: String,
}

/// Parse `domains.ini`. Unknown keys, comments (`#`, `;`) and rules without a phrase file are
/// ignored.
pub fn parse_rules(text: &str) -> Vec<DomainRule> {
    let mut rules: Vec<DomainRule> = Vec::new();
    let mut cur: Option<DomainRule> = None;
    let finish = |cur: &mut Option<DomainRule>, rules: &mut Vec<DomainRule>| {
        if let Some(rule) = cur.take()
            && !rule.phrases.is_empty()
        {
            rules.push(rule);
        }
    };
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            finish(&mut cur, &mut rules);
            cur = Some(DomainRule {
                name: name.trim().to_string(),
                exes: vec![],
                keywords: vec![],
                threshold: DEFAULT_THRESHOLD,
                phrases: String::new(),
            });
            continue;
        }
        let (Some(rule), Some((key, value))) = (cur.as_mut(), line.split_once('=')) else {
            continue;
        };
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "exe" => {
                rule.exes = split_list(value)
                    .map(|s| s.to_ascii_lowercase())
                    .collect()
            }
            "keywords" => rule.keywords = split_list(value).map(|s| s.replace('_', " ")).collect(),
            "threshold" => {
                if let Ok(n) = value.parse::<usize>() {
                    rule.threshold = n.max(1);
                }
            }
            "phrases" => rule.phrases = value.to_string(),
            _ => {}
        }
    }
    finish(&mut cur, &mut rules);
    rules
}

fn split_list(value: &str) -> impl Iterator<Item = &str> {
    // keywords may contain a space-significant `_`; only commas separate entries
    value.split(',').map(str::trim).filter(|s| !s.is_empty())
}

/// Return the first rule that matches the program `exe` (a file name or a full path) or whose
/// keywords appear in `preceding` (the text before the cursor, when the application exposes it).
pub fn classify<'a>(
    rules: &'a [DomainRule],
    exe: &str,
    preceding: Option<&str>,
) -> Option<&'a DomainRule> {
    let exe_name = exe
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(exe)
        .to_ascii_lowercase();
    rules.iter().find(|rule| {
        if rule.exes.iter().any(|e| *e == exe_name) {
            return true;
        }
        let Some(text) = preceding else {
            return false;
        };
        if rule.keywords.is_empty() {
            return false;
        }
        let hits = rule
            .keywords
            .iter()
            .filter(|k| text.contains(k.as_str()))
            .count();
        hits >= rule.threshold
    })
}

/// The rules and phrase packs installed in one folder.
#[derive(Debug, Clone, Default)]
pub struct Domains {
    dir: PathBuf,
    rules: Vec<DomainRule>,
}

impl Domains {
    /// Load `<dir>\domains.ini`. A missing or unreadable file means no domains.
    pub fn load(dir: &Path) -> Domains {
        let rules = fs::read_to_string(dir.join("domains.ini"))
            .map(|text| parse_rules(&text))
            .unwrap_or_default();
        Domains {
            dir: dir.to_path_buf(),
            rules,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    pub fn classify(&self, exe: &str, preceding: Option<&str>) -> Option<&DomainRule> {
        classify(&self.rules, exe, preceding)
    }

    /// Read the phrase pack of `rule`: `(bopomofo, phrase, weight)` tuples.
    pub fn phrases(&self, rule: &DomainRule) -> Vec<(String, String, f64)> {
        // a rule may only name a file inside the domains folder
        let name = Path::new(&rule.phrases);
        if name.components().count() != 1 {
            return vec![];
        }
        fs::read_to_string(self.dir.join(name))
            .map(|text| chewing::editor::parse_domain_phrases(&text))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INI: &str = "\u{feff}# comment\n\
        [rust]\nexe = RustRover64.exe, clion64.exe\nkeywords = fn_, impl_, cargo, ::\nthreshold = 2\nphrases = rust.csv\n\
        [python]\nkeywords = def_, import_, self.\nphrases = python.csv\n\
        [broken]\nexe = x.exe\n";

    #[test]
    fn parses_rules_and_skips_rules_without_phrases() {
        let rules = parse_rules(INI);
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].name, "rust");
        assert_eq!(rules[0].exes, vec!["rustrover64.exe", "clion64.exe"]);
        assert_eq!(rules[0].keywords, vec!["fn ", "impl ", "cargo", "::"]);
        assert_eq!(rules[0].threshold, 2);
        assert_eq!(rules[1].threshold, DEFAULT_THRESHOLD);
    }

    #[test]
    fn exe_match_ignores_case_and_directory() {
        let rules = parse_rules(INI);
        let hit = classify(&rules, r"C:\Program Files\JetBrains\RUSTROVER64.EXE", None);
        assert_eq!(hit.map(|r| r.name.as_str()), Some("rust"));
        assert!(classify(&rules, "notepad.exe", None).is_none());
    }

    #[test]
    fn keywords_need_the_threshold_of_distinct_hits() {
        let rules = parse_rules(INI);
        let one = "let x = cargo";
        assert!(classify(&rules, "notepad.exe", Some(one)).is_none());
        // the same keyword repeated does not count twice
        assert!(classify(&rules, "notepad.exe", Some("cargo cargo cargo")).is_none());
        let rust = "fn main() {\n    let v = Vec::<u8>::new();\n}";
        assert_eq!(
            classify(&rules, "notepad.exe", Some(rust)).map(|r| r.name.as_str()),
            Some("rust")
        );
        let py = "import os\ndef f(self):\n    return self.x";
        assert_eq!(
            classify(&rules, "code.exe", Some(py)).map(|r| r.name.as_str()),
            Some("python")
        );
    }

    #[test]
    fn unreadable_text_falls_back_to_exe_only() {
        let rules = parse_rules(INI);
        assert!(classify(&rules, "code.exe", None).is_none());
        assert!(classify(&rules, "clion64.exe", None).is_some());
    }

    #[test]
    fn phrase_file_must_stay_inside_the_domains_folder() {
        let dir = std::env::temp_dir().join(format!("chewing_domains_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("rust.csv"), "所有權,ㄙㄨㄛˇ ㄧㄡˇ ㄑㄩㄢˊ,1.0\n").unwrap();
        fs::write(
            dir.join("domains.ini"),
            "[rust]\nexe = a.exe\nphrases = rust.csv\n[evil]\nexe = b.exe\nphrases = ..\\rust.csv\n",
        )
        .unwrap();
        let domains = Domains::load(&dir);
        let rust = domains.classify("a.exe", None).unwrap();
        assert_eq!(domains.phrases(rust).len(), 1);
        let evil = domains.classify("b.exe", None).unwrap();
        assert!(domains.phrases(evil).is_empty());
        assert!(Domains::load(&dir.join("missing")).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
