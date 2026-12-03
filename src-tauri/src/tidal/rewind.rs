//! TIDAL Rewind (#129), checked on 2026-12-03 (Rewind 2026).
//!
//! - The home feed's first row (`moduleId: SHORTCUT_LIST`) carries a `DEEP_LINK` item
//!   `{id: "rewind_url", title: "Rewind 2026", externalUrl: true,
//!   url: "https://rewind.tidal.com/2026/<user id>?src=app&lang=…"}` while Rewind runs.
//!   The URL is personal: it is kept here, never sent to the UI, never logged.
//! - The year's mix is a `HISTORY_YEARLY_MIX` titled with the year ("2026"), in the
//!   `HISTORY_MIXES` row and in `favorites/mixes` once liked. Its images are on
//!   `rewind.tidal.com` (allowed in the CSP's `img-src`).
//!
//! While the feed carries the link, the most recent yearly mix goes first in the Shortcuts
//! row, followed by the Rewind card. Nothing depends on the date: it follows what TIDAL
//! publishes.

use std::sync::Mutex;

use serde::Deserialize;

use super::models::{HomeRow, MediaItem, MixSummary};

/// Rewind's site, opened when the personal link is not known.
pub const REWIND_HOME: &str = "https://rewind.tidal.com/";
const REWIND_HOST: &str = "rewind.tidal.com";
const REWIND_LINK_ID: &str = "rewind_url";
/// `moduleId` of the home's Shortcuts row.
pub(super) const SHORTCUTS_KEY: &str = "SHORTCUT_LIST";
const YEARLY_MIX: &str = "HISTORY_YEARLY_MIX";

/// Rewind link found in the home feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RewindLink {
    pub title: String,
    pub url: String,
}

/// Personal Rewind link of the last home read, for `open_rewind`.
#[derive(Default)]
pub(super) struct RewindState(Mutex<Option<String>>);

impl RewindState {
    pub(super) fn set(&self, url: Option<String>) {
        if let Ok(mut current) = self.0.lock() {
            *current = url;
        }
    }

    fn get(&self) -> Option<String> {
        self.0.lock().ok().and_then(|u| u.clone())
    }
}

impl super::TidalClient {
    /// Address to open for "Rewind": the personal link seen in the home feed, otherwise
    /// Rewind's site.
    pub fn rewind_url(&self) -> String {
        self.rewind.get().unwrap_or_else(|| REWIND_HOME.to_owned())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawDeepLink {
    id: Option<String>,
    title: Option<String>,
    url: Option<String>,
}

/// Rewind link of a `DEEP_LINK` item, only if it points to `https://rewind.tidal.com/`.
pub(super) fn rewind_link(data: &serde_json::Value) -> Option<RewindLink> {
    let raw = RawDeepLink::deserialize(data).ok()?;
    let url = raw.url?;
    if !is_rewind_url(&url) {
        if raw.id.as_deref() == Some(REWIND_LINK_ID) {
            tracing::warn!("Rewind link outside {REWIND_HOST}, ignored");
        }
        return None;
    }
    let title = raw
        .title
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "Rewind".to_owned());
    Some(RewindLink { title, url })
}

/// `https`, exactly `rewind.tidal.com`, no credentials or port.
fn is_rewind_url(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some(REWIND_HOST)
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
    })
}

/// Year in a yearly mix's title ("2026").
fn mix_year(mix: &MixSummary) -> Option<u16> {
    mix.title
        .split(|c: char| !c.is_ascii_digit())
        .find(|part| part.len() == 4)
        .and_then(|y| y.parse().ok())
}

/// Most recent yearly mix of the rows (highest year, the first one without a year
/// otherwise).
fn latest_yearly_mix(rows: &[HomeRow]) -> Option<MixSummary> {
    rows.iter()
        .flat_map(|r| &r.items)
        .filter_map(|item| match item {
            MediaItem::Mix(m) if m.mix_type.as_deref() == Some(YEARLY_MIX) => Some(m),
            _ => None,
        })
        .max_by_key(|m| mix_year(m))
        .cloned()
}

/// Puts the Rewind card on the Shortcuts row and the most recent yearly mix first in it,
/// when the feed carries a Rewind link. Rows are left as they are otherwise.
pub(super) fn apply(rows: &mut [HomeRow], link: Option<&RewindLink>) {
    let Some(link) = link else { return };
    let mix = latest_yearly_mix(rows);
    let Some(shortcuts) = rows.iter_mut().find(|r| r.key == SHORTCUTS_KEY) else {
        return;
    };
    shortcuts.rewind = Some(link.title.clone());
    if let Some(mix) = mix {
        shortcuts
            .items
            .retain(|item| !matches!(item, MediaItem::Mix(m) if m.id == mix.id));
        shortcuts.items.insert(0, MediaItem::Mix(mix));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mix(id: &str, title: &str, kind: &str) -> MediaItem {
        MediaItem::Mix(MixSummary {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            image_url: None,
            mix_type: Some(kind.into()),
        })
    }

    fn row(key: &str, items: Vec<MediaItem>) -> HomeRow {
        HomeRow {
            key: key.into(),
            title: key.into(),
            items,
            rewind: None,
        }
    }

    fn link() -> RewindLink {
        RewindLink {
            title: "Rewind 2026".into(),
            url: "https://rewind.tidal.com/2026/u?src=app".into(),
        }
    }

    #[test]
    fn reads_the_feed_link() {
        let data = json!({"externalUrl": true, "id": "rewind_url", "title": "Rewind 2026",
                          "url": "https://rewind.tidal.com/2026/00000000-0000-4000-8000-000000000000?src=app&lang=en_US"});
        let found = rewind_link(&data).unwrap();
        assert_eq!(found.title, "Rewind 2026");
        assert!(found.url.ends_with("?src=app&lang=en_US"));
    }

    #[test]
    fn other_links_are_ignored() {
        let tracks = json!({"externalUrl": false, "id": "tidal://my-collection/tracks",
                            "title": "My Tracks", "url": "tidal://my-collection/tracks"});
        assert_eq!(rewind_link(&tracks), None);
        for url in [
            "http://rewind.tidal.com/2026/u",
            "https://rewind.tidal.com.evil.example/2026/u",
            "https://evil.example/rewind.tidal.com",
            "https://user@rewind.tidal.com/2026/u",
            "https://rewind.tidal.com:8443/2026/u",
        ] {
            let data = json!({"id": "rewind_url", "title": "Rewind", "url": url});
            assert_eq!(rewind_link(&data), None, "{url}");
        }
    }

    #[test]
    fn missing_title_falls_back() {
        let data = json!({"url": "https://rewind.tidal.com/2026/u"});
        assert_eq!(rewind_link(&data).unwrap().title, "Rewind");
    }

    #[test]
    fn latest_yearly_mix_first_in_shortcuts() {
        let mut rows = vec![
            row(SHORTCUTS_KEY, vec![mix("d", "My Mix 1", "DAILY_MIX")]),
            row(
                "HISTORY_MIXES",
                vec![
                    mix("y25", "2025", YEARLY_MIX),
                    mix("y26", "2026", YEARLY_MIX),
                    mix("all", "My Most Listened", "HISTORY_ALLTIME_MIX"),
                ],
            ),
        ];
        apply(&mut rows, Some(&link()));
        let shortcuts = &rows[0];
        assert_eq!(shortcuts.rewind.as_deref(), Some("Rewind 2026"));
        assert!(matches!(&shortcuts.items[0], MediaItem::Mix(m) if m.id == "y26"));
        assert_eq!(shortcuts.items.len(), 2);
        // The other rows are untouched.
        assert_eq!(rows[1].items.len(), 3);
        assert_eq!(rows[1].rewind, None);
    }

    #[test]
    fn yearly_mix_already_in_shortcuts_is_moved() {
        let mut rows = vec![row(
            SHORTCUTS_KEY,
            vec![
                mix("d", "My Mix 1", "DAILY_MIX"),
                mix("y26", "2026", YEARLY_MIX),
            ],
        )];
        apply(&mut rows, Some(&link()));
        let ids: Vec<_> = rows[0]
            .items
            .iter()
            .map(|i| match i {
                MediaItem::Mix(m) => m.id.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(ids, ["y26", "d"]);
    }

    #[test]
    fn nothing_without_a_link() {
        let mut rows = vec![
            row(SHORTCUTS_KEY, vec![mix("d", "My Mix 1", "DAILY_MIX")]),
            row("HISTORY_MIXES", vec![mix("y26", "2026", YEARLY_MIX)]),
        ];
        let before = rows.clone();
        apply(&mut rows, None);
        assert_eq!(rows, before);
    }

    #[test]
    fn card_without_yearly_mix() {
        let mut rows = vec![row(SHORTCUTS_KEY, vec![mix("d", "My Mix 1", "DAILY_MIX")])];
        apply(&mut rows, Some(&link()));
        assert_eq!(rows[0].rewind.as_deref(), Some("Rewind 2026"));
        assert_eq!(rows[0].items.len(), 1);
    }

    #[test]
    fn year_from_title() {
        let MediaItem::Mix(m) = mix("y", "Rewind 2026", YEARLY_MIX) else {
            unreachable!()
        };
        assert_eq!(mix_year(&m), Some(2026));
        let MediaItem::Mix(m) = mix("y", "My Mix 12", YEARLY_MIX) else {
            unreachable!()
        };
        assert_eq!(mix_year(&m), None);
    }
}
