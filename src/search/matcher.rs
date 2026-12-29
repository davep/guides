//! Compiled text/regex matcher for both in-entry find and background search.

use std::ops::Range;

use regex::{Regex, RegexBuilder};
use thiserror::Error;

use crate::guide_engine::{EntryKind, EntryLine};

#[derive(Debug, Error)]
pub enum MatchError {
    #[error("empty search query")]
    EmptyQuery,

    #[error("invalid regular expression: {0}")]
    InvalidRegex(#[from] regex::Error),
}

/// A single match inside a loaded entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryMatch {
    pub line_index: usize,
    /// Byte range inside `EntryLine::plain`.
    pub byte_range: Range<usize>,
}

/// Unified plain-substring / regex matcher.
#[derive(Debug, Clone)]
pub struct TextMatcher {
    regex: Regex,
}

impl TextMatcher {
    /// Compile a matcher from user query and flags.
    pub fn compile(query: &str, case_sensitive: bool, use_regex: bool) -> Result<Self, MatchError> {
        if query.is_empty() {
            return Err(MatchError::EmptyQuery);
        }
        let pattern = if use_regex {
            query.to_string()
        } else {
            regex::escape(query)
        };
        let regex = RegexBuilder::new(&pattern)
            .case_insensitive(!case_sensitive)
            .build()?;
        Ok(Self { regex })
    }

    /// Quick boolean check whether `text` matches at least once.
    #[inline]
    pub fn is_match(&self, text: &str) -> bool {
        self.regex.is_match(text)
    }

    /// Find all non-overlapping byte ranges matching inside a single line.
    pub fn find_in_line(&self, text: &str) -> Vec<Range<usize>> {
        self.regex
            .find_iter(text)
            .filter(|m| m.start() < m.end())
            .map(|m| m.start()..m.end())
            .collect()
    }

    /// Find all matches across every line of an entry.
    ///
    /// When `kind == EntryKind::Short` and `prefer_short_bol` is enabled (WEG option),
    /// matches at the beginning of a line's non-whitespace content are ranked before
    /// mid-line matches while preserving line order within each group.
    pub fn find_in_entry(
        &self,
        lines: &[EntryLine],
        kind: EntryKind,
        prefer_short_bol: bool,
    ) -> Vec<EntryMatch> {
        let mut bol_matches = Vec::new();
        let mut other_matches = Vec::new();

        for (line_index, line) in lines.iter().enumerate() {
            let trimmed_start = line.plain.find(|c: char| !c.is_whitespace()).unwrap_or(0);

            for range in self.find_in_line(&line.plain) {
                let is_bol = range.start <= trimmed_start;
                let entry_match = EntryMatch {
                    line_index,
                    byte_range: range,
                };
                if kind == EntryKind::Short && prefer_short_bol && is_bol {
                    bol_matches.push(entry_match);
                } else {
                    other_matches.push(entry_match);
                }
            }
        }

        if bol_matches.is_empty() {
            other_matches
        } else {
            bol_matches.extend(other_matches);
            bol_matches
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_insensitive_plain_search_escapes_metachars() {
        let m = TextMatcher::compile("Alert()", false, false).unwrap();
        assert!(m.is_match("  OL_ALERT() sets title"));
        assert!(!m.is_match("AlertX"));
        let ranges = m.find_in_line("Call alert() and ALERT()");
        assert_eq!(ranges, vec![5..12, 17..24]);
    }

    #[test]
    fn regex_search_and_error_reporting() {
        let m = TextMatcher::compile(r"^\s*OL_\w+", true, true).unwrap();
        assert!(m.is_match("  OL_95AppTitle()"));
        assert!(!m.is_match("  ol_95AppTitle()"));
        assert!(TextMatcher::compile("[unclosed", false, true).is_err());
    }

    #[test]
    fn short_entry_bol_preference_orders_bol_hits_first() {
        let lines = vec![
            EntryLine::new("  OtherFunc()  see MyFunc()".into(), Some(10)),
            EntryLine::new("  MyFunc()     does stuff".into(), Some(20)),
        ];
        let m = TextMatcher::compile("MyFunc", false, false).unwrap();

        let normal = m.find_in_entry(&lines, EntryKind::Short, false);
        assert_eq!(normal[0].line_index, 0);
        assert_eq!(normal[1].line_index, 1);

        let bol = m.find_in_entry(&lines, EntryKind::Short, true);
        assert_eq!(bol[0].line_index, 1);
        assert_eq!(bol[1].line_index, 0);
    }
}
