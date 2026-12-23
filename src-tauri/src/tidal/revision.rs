//! Revision of the liked tracks (#309): the ETag of `favorites/tracks`, with the time of the read
//! it comes from (`<Unix seconds>:<ETag>`).
//!
//! The ETag is the time of the last like or removal, the same on every page (checked on
//! 2026-12-23). It says nothing of a track that TIDAL removed or put back, nor of a corrected
//! title: a revision expires, and the list is then read again in full.

use std::time::{SystemTime, UNIX_EPOCH};

const MAX_AGE_SECS: u64 = 24 * 3600;

pub(super) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(super) fn dated(etag: &str, now: u64) -> String {
    format!("{now}:{etag}")
}

/// ETag of a revision that can still be asked about, `None` if it expired or is not one.
pub(super) fn usable(revision: &str, now: u64) -> Option<&str> {
    let (read_at, etag) = revision.split_once(':')?;
    // Read in the future: the clock was set back, so its age is unknown.
    let age = now.checked_sub(read_at.parse().ok()?)?;
    (age < MAX_AGE_SECS && !etag.is_empty()).then_some(etag)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ETAG: &str = "\"1797812625805\"";

    #[test]
    fn a_revision_is_usable_for_a_day() {
        let revision = dated(ETAG, 1_000);
        assert_eq!(usable(&revision, 1_000), Some(ETAG));
        assert_eq!(usable(&revision, 1_000 + MAX_AGE_SECS - 1), Some(ETAG));
        assert_eq!(usable(&revision, 1_000 + MAX_AGE_SECS), None);
        assert_eq!(usable(&revision, 999), None);
    }

    #[test]
    fn anything_else_means_a_full_read() {
        for bad in ["", ETAG, "1000:", ":x", "soon:x", "-5:x"] {
            assert_eq!(usable(bad, 1_000), None, "{bad:?}");
        }
        // Only the first separator counts: an ETag may contain others.
        assert_eq!(usable("1000:W/\"a:b\"", 1_000), Some("W/\"a:b\""));
    }
}
