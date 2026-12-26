//! Personalized home: v2 `home/feed/static?deviceType=BROWSER&platform=WEB&locale=…`,
//! rows `{moduleId, title, items: [{type, data}]}`.
//!
//! The feed is paged (gitea#207, verified on 2026-11-05): the response's `page.cursor`, passed
//! back as `cursor=` with the same parameters, gives the next page; `null` on the last one.
//! Two pages seen (11 then 7 rows), all `moduleId`s different, ~0.5 s each. The first page
//! is rendered alone (`home_start`), then the rest is read separately (`home_rest`), which
//! restarts from the first page kept here: home shows as fast as before.

use std::sync::Mutex;

use super::Result;
use super::api::{API_V2, TidalClient};
use super::mix::RawMix;
use super::models::{HomeRow, MediaItem};
use super::raw::{RawAlbumFull, RawArtistFull, RawHome, RawHomePage, RawHomeRow, RawPlaylist};
use super::rewind::{self, RewindLink};

/// Maximum number of pages read (two exist).
const MAX_PAGES: usize = 5;

/// Home as just read.
pub struct HomeRead {
    pub rows: Vec<HomeRow>,
    /// Every page is there. Otherwise `home_rest` reads the others, or one of them failed.
    pub complete: bool,
    /// Account and language it was read for.
    pub user: u64,
    pub locale: &'static str,
}

/// First page read by `home_start`, with the next page's cursor, kept for `home_rest`.
#[derive(Default)]
pub(super) struct HomeCache(Mutex<Option<FirstPage>>);

impl HomeCache {
    pub(super) fn clear(&self) {
        if let Ok(mut guard) = self.0.lock() {
            *guard = None;
        }
    }
}

struct FirstPage {
    user: u64,
    locale: &'static str,
    rows: Vec<HomeRow>,
    rewind: Option<RewindLink>,
    cursor: String,
}

impl TidalClient {
    /// All the home rows, later pages included. Only albums, artists, playlists and mixes
    /// are kept (`TRACK` without an album is ignored, and of the `DEEP_LINK`s only Rewind's,
    /// `rewind.rs`). Tests only: the app
    /// goes through `home_start` then `home_rest`.
    #[cfg(test)]
    pub async fn home(&self) -> Result<Vec<HomeRow>> {
        let start = self.home_start().await?;
        if start.complete {
            return Ok(start.rows);
        }
        Ok(self.home_rest().await?.rows)
    }

    /// First page alone: `home_rest` must be called unless it is `complete`.
    pub async fn home_start(&self) -> Result<HomeRead> {
        let since = self.account_mark();
        let user = self.user_id().await?;
        let locale = crate::i18n::tidal_locale();
        let raw = self.home_page(locale, None).await?;
        let (mut rows, link) = home_rows(raw.items, user);
        self.first_page_rewind(&mut rows, link.as_ref(), since)
            .await;
        let cursor = next_cursor(raw.page, &[]);
        let complete = cursor.is_none();
        let first = cursor.map(|cursor| FirstPage {
            user,
            locale,
            rows: rows.clone(),
            rewind: link,
            cursor,
        });
        self.for_account(since, || {
            if let Ok(mut kept) = self.home.0.lock() {
                *kept = first;
            }
        })
        .await;
        Ok(HomeRead {
            rows,
            complete,
            user,
            locale,
        })
    }

    /// All the rows: the first page kept by `home_start` (read again if it is missing or no
    /// longer matches the account or language), then the following ones. A later page that
    /// fails is logged: home keeps the previous ones.
    pub async fn home_rest(&self) -> Result<HomeRead> {
        let since = self.account_mark();
        let user = self.user_id().await?;
        let locale = crate::i18n::tidal_locale();
        let first = self.home.0.lock().ok().and_then(|mut f| f.take());
        let (mut rows, link, cursor) = match first {
            Some(f) if f.user == user && f.locale == locale => (f.rows, f.rewind, Some(f.cursor)),
            _ => {
                let raw = self.home_page(locale, None).await?;
                let (mut rows, link) = home_rows(raw.items, user);
                self.first_page_rewind(&mut rows, link.as_ref(), since)
                    .await;
                (rows, link, next_cursor(raw.page, &[]))
            }
        };
        let mut complete = true;
        let mut cursors: Vec<String> = cursor.into_iter().collect();
        while let Some(cursor) = cursors.last() {
            let raw = match self.home_page(locale, Some(cursor)).await {
                Ok(raw) => raw,
                Err(e) => {
                    tracing::warn!("home page {}: {e}", cursors.len() + 1);
                    complete = false;
                    break;
                }
            };
            rows.extend(home_rows(raw.items, user).0);
            match next_cursor(raw.page, &cursors) {
                Some(next) => cursors.push(next),
                None => break,
            }
        }
        // A yearly mix may come on a later page (the Shortcuts row is on the first one).
        rewind::apply(&mut rows, link.as_ref());
        Ok(HomeRead {
            rows,
            complete,
            user,
            locale,
        })
    }

    /// Rewind (#129) of the first page, which holds the Shortcuts row: remembers the
    /// personal link (forgotten when the feed no longer has it) and updates the rows.
    async fn first_page_rewind(&self, rows: &mut [HomeRow], link: Option<&RewindLink>, since: u64) {
        self.for_account(since, || self.rewind.set(link.map(|l| l.url.clone())))
            .await;
        rewind::apply(rows, link);
    }

    async fn home_page(&self, locale: &str, cursor: Option<&str>) -> Result<RawHome> {
        let mut query = vec![
            ("deviceType", "BROWSER".to_owned()),
            ("locale", locale.to_owned()),
            ("platform", "WEB".to_owned()),
        ];
        if let Some(cursor) = cursor {
            query.push(("cursor", cursor.to_owned()));
        }
        self.get_at(API_V2, "home/feed/static", &query).await
    }
}

/// Cursor of the next page, unless it is empty, already followed, or the page limit is
/// reached (`seen` = cursors already followed; the first page has none).
fn next_cursor(page: Option<RawHomePage>, seen: &[String]) -> Option<String> {
    let cursor = page?.cursor.filter(|c| !c.trim().is_empty())?;
    (seen.len() + 1 < MAX_PAGES && !seen.contains(&cursor)).then_some(cursor)
}

/// Rows kept from a page (a row without a readable item is dropped), and the page's
/// Rewind link if any. Several rows may share a key ("Because you listened to"): the
/// layout groups them (`home_layout.rs`).
fn home_rows(raw: Vec<RawHomeRow>, user: u64) -> (Vec<HomeRow>, Option<RewindLink>) {
    let mut link = None;
    let rows = raw
        .into_iter()
        .filter_map(|row| {
            let mut items = Vec::new();
            for it in row.items {
                if it.kind == "DEEP_LINK" {
                    link = link.take().or_else(|| rewind::rewind_link(&it.data));
                } else if let Some(item) = home_item(&it.kind, it.data, Some(user)) {
                    items.push(item);
                }
            }
            let title = row.title.unwrap_or_default();
            (!items.is_empty()).then(|| HomeRow {
                key: row_key(row.module_id.as_deref(), &title),
                title,
                items,
                rewind: None,
            })
        })
        .collect();
    (rows, link)
}

/// Stable key of a home row: the API's `moduleId` (the title is translated and may
/// change), otherwise the normalized title, prefixed so it never collides with a `moduleId`.
fn row_key(module_id: Option<&str>, title: &str) -> String {
    match module_id.map(str::trim).filter(|m| !m.is_empty()) {
        Some(id) => id.to_owned(),
        None => format!("title:{}", title.trim().to_lowercase()),
    }
}

fn home_item(kind: &str, data: serde_json::Value, user: Option<u64>) -> Option<MediaItem> {
    match kind {
        "ALBUM" => serde_json::from_value::<RawAlbumFull>(data)
            .ok()
            .map(|a| MediaItem::Album(a.into())),
        "ARTIST" => serde_json::from_value::<RawArtistFull>(data)
            .ok()
            .map(|a| MediaItem::Artist(a.into())),
        "PLAYLIST" => serde_json::from_value::<RawPlaylist>(data)
            .ok()
            .map(|p| MediaItem::Playlist(p.into_summary(user))),
        "MIX" => serde_json::from_value::<RawMix>(data)
            .ok()
            .and_then(RawMix::into_summary)
            .map(MediaItem::Mix),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page(cursor: Option<&str>) -> Option<RawHomePage> {
        Some(RawHomePage {
            cursor: cursor.map(str::to_owned),
        })
    }

    #[test]
    fn next_cursor_follows_until_end() {
        assert_eq!(next_cursor(page(Some("A")), &[]), Some("A".to_owned()));
        assert_eq!(next_cursor(page(None), &["A".into()]), None);
        assert_eq!(next_cursor(page(Some(" ")), &[]), None);
        assert_eq!(next_cursor(None, &[]), None);
        // A cursor already followed does not loop.
        assert_eq!(next_cursor(page(Some("A")), &["A".into()]), None);
    }

    #[test]
    fn next_cursor_bounded() {
        let seen: Vec<String> = (1..MAX_PAGES).map(|i| i.to_string()).collect();
        let below = &seen[..seen.len() - 1];
        assert_eq!(next_cursor(page(Some("x")), below), Some("x".to_owned()));
        assert_eq!(next_cursor(page(Some("x")), &seen), None);
    }

    #[test]
    fn page_cursor_decoded() {
        let raw: RawHome =
            serde_json::from_value(json!({"items": [], "page": {"cursor": "U1VHR0VTVEVE"}}))
                .unwrap();
        assert_eq!(next_cursor(raw.page, &[]), Some("U1VHR0VTVEVE".to_owned()));
        let last: RawHome =
            serde_json::from_value(json!({"items": [], "page": {"cursor": null}})).unwrap();
        assert_eq!(next_cursor(last.page, &[]), None);
        let none: RawHome = serde_json::from_value(json!({"items": []})).unwrap();
        assert!(none.page.is_none());
    }

    #[test]
    fn rows_keep_shared_keys() {
        let album = |id: u64| json!({"type": "ALBUM", "data": {"id": id, "title": "a"}});
        let raw: RawHome = serde_json::from_value(json!({"items": [
            {"moduleId": "BECAUSE_YOU_LISTENED_TO_ALBUM", "title": "Parce que", "items": [album(1)]},
            {"moduleId": "BECAUSE_YOU_LISTENED_TO_ALBUM", "title": "Parce que", "items": [album(2)]},
            {"moduleId": "NEW_TRACK_SUGGESTIONS", "title": "Titres", "items": [{"type": "TRACK", "data": {}}]},
        ]}))
        .unwrap();
        let (rows, link) = home_rows(raw.items, 1);
        assert_eq!(rows.len(), 2);
        assert_eq!(link, None);
        assert!(
            rows.iter()
                .all(|r| r.key == "BECAUSE_YOU_LISTENED_TO_ALBUM")
        );
    }

    /// The Rewind link of the Shortcuts row is read; the other deep links are dropped
    /// (#129).
    #[test]
    fn rows_read_the_rewind_link() {
        let raw: RawHome = serde_json::from_value(json!({"items": [
            {"moduleId": "SHORTCUT_LIST", "title": "Shortcuts", "items": [
                {"type": "DEEP_LINK", "data": {"id": "rewind_url", "title": "Rewind 2026",
                    "url": "https://rewind.tidal.com/2026/u?src=app"}},
                {"type": "DEEP_LINK", "data": {"id": "tidal://my-collection/tracks",
                    "title": "My Tracks", "url": "tidal://my-collection/tracks"}},
                {"type": "ALBUM", "data": {"id": 1, "title": "a"}},
            ]},
        ]}))
        .unwrap();
        let (rows, link) = home_rows(raw.items, 1);
        assert_eq!(rows[0].items.len(), 1);
        assert_eq!(link.unwrap().title, "Rewind 2026");
    }

    #[test]
    fn row_key_prefers_module_id() {
        assert_eq!(
            row_key(Some("YOUR_FAVORITE_ARTISTS"), "Vos artistes préférés"),
            "YOUR_FAVORITE_ARTISTS"
        );
        assert_eq!(row_key(Some("  "), " Pour Vous "), "title:pour vous");
        assert_eq!(row_key(None, "Pour vous"), "title:pour vous");
    }

    #[test]
    fn home_items_by_kind() {
        let album = json!({"id": 1, "title": "a", "cover": "x-y", "artists": [{"id": 2, "name": "b"}],
                           "mediaMetadata": {"tags": ["HIRES_LOSSLESS"]}});
        assert!(matches!(home_item("ALBUM", album, None), Some(MediaItem::Album(a)) if a.hires));
        let mix = json!({"id": "m", "type": "DISCOVERY_MIX", "titleTextInfo": {"text": "My Daily Discovery"}});
        assert!(
            matches!(home_item("MIX", mix, None), Some(MediaItem::Mix(m)) if m.title == "My Daily Discovery")
        );
        let untitled = json!({"id": "m"});
        assert_eq!(home_item("MIX", untitled, None), None);
        let broken = json!({"title": "sans id"});
        assert_eq!(home_item("ARTIST", broken, None), None);
    }

    /// The `kind` tag of `MediaItem` must not conflict with any field.
    #[test]
    fn media_item_tag_is_unique() {
        let album = json!({"id": 1, "title": "a", "type": "SINGLE"});
        let item = home_item("ALBUM", album, None).unwrap();
        let text = serde_json::to_string(&item).unwrap();
        assert_eq!(text.matches("\"kind\"").count(), 1);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["kind"], "album");
        assert_eq!(value["albumType"], "SINGLE");
    }
}
