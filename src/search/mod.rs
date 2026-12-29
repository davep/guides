//! Search engine supporting:
//! - Current-entry find with inline match highlighting & Short-entry BOL priority
//! - Non-blocking background guide-wide and directory-wide search via worker thread

pub mod matcher;
pub mod worker;

pub use matcher::{EntryMatch, MatchError, TextMatcher};
pub use worker::{SearchEvent, SearchHit, SearchManager, SearchRequest, SearchScope};
