//! The list as the JSON:API gives it (#546): identifiers, page by page.

use serde::Deserialize;

use super::super::api::{Call, OPEN_API};
use super::super::date::timestamp_ms;
use super::super::models::TrackId;
use super::super::{Result, TidalClient};

pub(super) const ITEMS_PATH: &str = "userCollectionSaveForLaters/me/relationships/items";
/// Pages read at most (20 items each): beyond that, the list is reported as truncated.
const MAX_PAGES: usize = 50;

/// An item of the list, as the API describes it.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum LaterRef {
    Track(TrackId),
    Album(u64),
    Artist(u64),
    Playlist(String),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct LaterEntry {
    pub target: LaterRef,
    pub added_at: Option<i64>,
}

impl TidalClient {
    /// All the pages of identifiers; `true` if the page cap truncated the list.
    pub(super) async fn later_entries(&self) -> Result<(Vec<LaterEntry>, bool)> {
        let mut entries = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let sent_cursor = cursor.take();
            let query: Vec<(&str, String)> = sent_cursor
                .as_ref()
                .map(|c| vec![("page[cursor]", c.clone())])
                .unwrap_or_default();
            let page: RawItems = self
                .call(&Call::get(OPEN_API, ITEMS_PATH, &query))
                .await?
                .json()
                .await?;
            entries.extend(page.data.into_iter().filter_map(parse_entry));
            match page.links.and_then(RawLinks::next_cursor) {
                Some(next) if sent_cursor.as_deref() != Some(next.as_str()) => cursor = Some(next),
                Some(_) => {
                    tracing::warn!("{ITEMS_PATH}: repeated cursor, stopping pagination");
                    return Ok((entries, true));
                }
                None => return Ok((entries, false)),
            }
        }
        Ok((entries, true))
    }
}

fn parse_entry(raw: RawRef) -> Option<LaterEntry> {
    let target = match raw.kind.as_str() {
        "tracks" => LaterRef::Track(TrackId(raw.id.parse().ok()?)),
        "albums" => LaterRef::Album(raw.id.parse().ok()?),
        "artists" => LaterRef::Artist(raw.id.parse().ok()?),
        // The uuid ends up in a request path: it is checked.
        "playlists" if is_uuid(&raw.id) => LaterRef::Playlist(raw.id),
        _ => return None,
    };
    Some(LaterEntry {
        target,
        added_at: raw
            .meta
            .and_then(|m| m.added_at)
            .as_deref()
            .and_then(timestamp_ms),
    })
}

/// `8-4-4-4-12` hexadecimal characters.
fn is_uuid(s: &str) -> bool {
    let groups: Vec<&str> = s.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(g, n)| g.len() == n && g.chars().all(|c| c.is_ascii_hexdigit()))
}

#[derive(Deserialize)]
struct RawItems {
    #[serde(default)]
    data: Vec<RawRef>,
    links: Option<RawLinks>,
}

#[derive(Deserialize)]
struct RawRef {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    meta: Option<RawRefMeta>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRefMeta {
    added_at: Option<String>,
}

#[derive(Deserialize)]
struct RawLinks {
    next: Option<String>,
    meta: Option<RawLinksMeta>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLinksMeta {
    next_cursor: Option<String>,
}

impl RawLinks {
    /// Cursor of the next page, only if `next` exists.
    fn next_cursor(self) -> Option<String> {
        self.next?;
        self.meta?.next_cursor.filter(|c| !c.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "4ba30155-d807-446f-9e53-b67520ccfe83";

    #[test]
    fn parses_a_page() {
        let json = format!(
            r#"{{"data":[
                {{"id":"156749595","type":"tracks","meta":{{"addedAt":"2026-11-05T22:36:44.249097Z"}}}},
                {{"id":"574131217","type":"albums","meta":{{"addedAt":"2026-11-05T12:48:04.170046Z"}}}},
                {{"id":"12979","type":"artists"}},
                {{"id":"{UUID}","type":"playlists"}},
                {{"id":"../ids","type":"playlists"}},
                {{"id":"42","type":"videos"}},
                {{"id":"abc","type":"tracks"}}
            ],
            "links":{{"self":"/x","next":"/x?page%5Bcursor%5D=20","meta":{{"nextCursor":"20"}}}}}}"#
        );
        let page: RawItems = serde_json::from_str(&json).unwrap();
        let cursor = page.links.and_then(RawLinks::next_cursor);
        let entries: Vec<LaterEntry> = page.data.into_iter().filter_map(parse_entry).collect();
        assert_eq!(cursor.as_deref(), Some("20"));
        let targets: Vec<&LaterRef> = entries.iter().map(|e| &e.target).collect();
        assert_eq!(
            targets,
            [
                &LaterRef::Track(TrackId(156_749_595)),
                &LaterRef::Album(574_131_217),
                &LaterRef::Artist(12_979),
                &LaterRef::Playlist(UUID.to_owned()),
            ]
        );
        assert_eq!(entries[0].added_at, Some(1_793_918_204_249));
        assert_eq!(entries[2].added_at, None);
    }

    #[test]
    fn last_page_has_no_cursor() {
        let page: RawItems = serde_json::from_str(r#"{"data":[],"links":{"self":"/x"}}"#).unwrap();
        assert_eq!(page.links.and_then(RawLinks::next_cursor), None);
        let page: RawItems = serde_json::from_str(r#"{"data":[]}"#).unwrap();
        assert!(page.links.is_none());
    }
}
