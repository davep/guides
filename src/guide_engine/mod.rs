//! Norton Guide viewing helpers built on top of `norton-guide`.
//!
//! Provides render-cached entries (`LoadedEntry` / `EntryLine`), per-guide
//! navigation history (`NavHistory`), and lightweight credits metadata
//! (`GuideCredits`) backed directly by `norton_guide::Header`.

pub mod entry;
pub mod history;

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use humansize::{DECIMAL, format_size};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use norton_guide::Header;

pub use entry::{EntryKind, EntryLine, LoadedEntry};
pub use history::{NavHistory, NavPoint};

const UNAVAILABLE_LABEL: &str = "Unavailable";

/// Display name for a Norton Guide: the trimmed header title if non-empty,
/// otherwise the file name (or `"Untitled Guide"`).
pub fn display_title(title: &str, path: &Path) -> String {
    let trimmed = title.trim();
    if !trimmed.is_empty() {
        trimmed.to_string()
    } else {
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled Guide".to_string())
    }
}

/// Format a byte count in a human-friendly SI decimal representation (e.g. `"242.3 kB"`).
pub fn format_file_size(bytes: u64) -> String {
    format_size(bytes, DECIMAL.decimal_places(1))
}

fn format_system_time_in_tz(time: SystemTime, tz: TimeZone) -> Option<String> {
    let ts = Timestamp::try_from(time).ok()?;
    Some(
        ts.to_zoned_datetime(tz)
            .strftime("%Y-%m-%d %H:%M:%S")
            .to_string(),
    )
}

/// Lightweight immutable snapshot passed to the Guide Credits dialog
/// (backed directly by `norton_guide::Header`, requiring no open file handle).
#[derive(Debug, Clone)]
pub struct GuideCredits {
    pub path: PathBuf,
    pub header: Header,
    pub file_size: Option<u64>,
    pub created: Option<SystemTime>,
}

impl GuideCredits {
    pub fn new(path: PathBuf, header: Header) -> Self {
        let metadata = std::fs::metadata(&path).ok();
        let file_size = metadata.as_ref().map(|m| m.len());
        let created = metadata.and_then(|m| m.created().ok());
        Self {
            path,
            header,
            file_size,
            created,
        }
    }

    pub fn display_title(&self) -> String {
        display_title(self.header.title(), &self.path)
    }

    pub fn credits_text(&self) -> String {
        self.header.credits_text()
    }

    /// Human-friendly file size (e.g. `"242.3 kB"`), or `"Unavailable"`.
    pub fn formatted_file_size(&self) -> String {
        self.file_size
            .map(format_file_size)
            .unwrap_or_else(|| UNAVAILABLE_LABEL.to_string())
    }

    /// Local creation timestamp formatted as `"YYYY-MM-DD HH:MM:SS"`, or `"Unavailable"`.
    pub fn formatted_created(&self) -> String {
        self.created
            .and_then(|t| format_system_time_in_tz(t, TimeZone::system()))
            .unwrap_or_else(|| UNAVAILABLE_LABEL.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn formats_file_sizes_in_human_friendly_si_units() {
        assert_eq!(format_file_size(0), "0 B");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(242_300), "242.3 kB");
        assert_eq!(format_file_size(242_340), "242.3 kB");
        assert_eq!(format_file_size(1_500_000), "1.5 MB");
    }

    #[test]
    fn formats_system_time_as_local_style_datetime_without_timezone() {
        // 2026-12-29T11:29:06Z
        let ts: Timestamp = "2026-12-29T11:29:06Z".parse().unwrap();
        let sys_time = UNIX_EPOCH + Duration::from_secs(ts.as_second() as u64);

        assert_eq!(
            format_system_time_in_tz(sys_time, TimeZone::UTC).as_deref(),
            Some("2026-12-29 11:29:06")
        );

        let plus_two = TimeZone::fixed(jiff::tz::offset(2));
        assert_eq!(
            format_system_time_in_tz(sys_time, plus_two).as_deref(),
            Some("2026-12-29 13:29:06")
        );
    }

    #[test]
    fn guide_credits_reports_file_metadata_and_unavailable_fallback() {
        let mut raw = Vec::with_capacity(378);
        raw.extend_from_slice(&0x474Eu16.to_le_bytes());
        raw.extend_from_slice(&[0u8; 4]);
        raw.extend_from_slice(&1u16.to_le_bytes());
        raw.extend_from_slice(&[0u8; 40 + 66 * 5]);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("meta.ng");
        std::fs::write(&path, &raw).unwrap();
        let header = Header::open(&path).unwrap();

        let credits = GuideCredits::new(path, header.clone());
        assert_eq!(credits.file_size, Some(378));
        assert_eq!(credits.formatted_file_size(), "378 B");
        let created_str = credits.formatted_created();
        if credits.created.is_some() {
            assert_eq!(created_str.len(), 19);
            assert_eq!(&created_str[4..5], "-");
            assert_eq!(&created_str[7..8], "-");
            assert_eq!(&created_str[10..11], " ");
            assert_eq!(&created_str[13..14], ":");
            assert_eq!(&created_str[16..17], ":");
        } else {
            assert_eq!(created_str, "Unavailable");
        }

        // Missing file / unavailable metadata falls back cleanly to "Unavailable".
        let missing = GuideCredits {
            path: PathBuf::from("/nonexistent/guide.ng"),
            header,
            file_size: None,
            created: None,
        };
        assert_eq!(missing.formatted_file_size(), "Unavailable");
        assert_eq!(missing.formatted_created(), "Unavailable");
    }
}
