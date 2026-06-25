//! Issue-reference extraction.
//!
//! A link configures a `ref_pattern` like `forge-{n}`; `{n}` is the issue
//! number and everything else is matched literally and case-insensitively. We
//! compile the pattern into a regex once per webhook and pull every referenced
//! number out of a piece of text (a commit message, a PR title, a branch name).
//!
//! Pure and unit-tested — no I/O — so the matching rules are easy to pin down.

use regex::Regex;

/// Turn a configured pattern into a compiled regex with a single `(\d+)` capture
/// group for the issue number. The literal parts of the pattern are regex-
/// escaped, so a pattern is always matched verbatim (no accidental metachars).
/// Matching is case-insensitive (`FORGE-12` == `forge-12`).
///
/// Returns `None` if the pattern has no `{n}` placeholder (nothing to capture)
/// or fails to compile — the caller then simply matches nothing.
pub fn compile(pattern: &str) -> Option<Regex> {
    let (head, tail) = pattern.split_once("{n}")?;
    let regex = format!(r"(?i){}(\d+){}", regex::escape(head), regex::escape(tail));
    Regex::new(&regex).ok()
}

/// Extract every issue number referenced in `text`, in order of first
/// appearance and de-duplicated. Numbers that overflow `i32` are skipped (no
/// real issue number is that large), so a malicious payload can't panic us.
pub fn extract(re: &Regex, text: &str) -> Vec<i32> {
    let mut out = Vec::new();
    for caps in re.captures_iter(text) {
        if let Ok(n) = caps[1].parse::<i32>() {
            if n > 0 && !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// Convenience: extract from several texts (PR title, body, branch, commit
/// messages) at once, de-duplicating across all of them.
pub fn extract_all<'a>(re: &Regex, texts: impl IntoIterator<Item = &'a str>) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::new();
    for text in texts {
        for n in extract(re, text) {
            if !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nums(pattern: &str, text: &str) -> Vec<i32> {
        let re = compile(pattern).expect("pattern compiles");
        extract(&re, text)
    }

    #[test]
    fn matches_default_pattern() {
        assert_eq!(nums("forge-{n}", "fixes forge-12 and forge-7"), vec![12, 7]);
    }

    #[test]
    fn case_insensitive() {
        assert_eq!(nums("forge-{n}", "Closes FORGE-42"), vec![42]);
    }

    #[test]
    fn dedupes_preserving_order() {
        assert_eq!(
            nums("forge-{n}", "forge-3 forge-3 forge-1 forge-3"),
            vec![3, 1]
        );
    }

    #[test]
    fn ignores_unrelated_numbers() {
        assert_eq!(nums("forge-{n}", "version 2.0, issue forge-9"), vec![9]);
    }

    #[test]
    fn custom_pattern_with_brackets() {
        // Literal characters (including regex metachars) are escaped.
        assert_eq!(nums("[ACME-{n}]", "see [ACME-100] for context"), vec![100]);
    }

    #[test]
    fn no_placeholder_pattern_compiles_to_none() {
        assert!(compile("no-placeholder").is_none());
    }

    #[test]
    fn extract_all_dedupes_across_sources() {
        let re = compile("forge-{n}").unwrap();
        let got = extract_all(
            &re,
            ["forge-1 in title", "forge-2 in body", "forge-1 again"],
        );
        assert_eq!(got, vec![1, 2]);
    }

    #[test]
    fn branch_name_reference() {
        assert_eq!(nums("forge-{n}", "feature/forge-55-add-login"), vec![55]);
    }
}
