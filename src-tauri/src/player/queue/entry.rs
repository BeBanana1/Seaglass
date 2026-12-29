//! Queue track with its origin: current track, history and manual queue.

use serde::{Deserialize, Serialize};

use crate::tidal::models::TrackId;

/// Where a track comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Origin {
    /// From the current context: the `pos` cursor points to it.
    Context,
    /// Added by the user to the manual queue ("Play next", "Add to queue").
    Manual,
    /// Neither: track of a context replaced since, or current track after "Clear queue".
    Detached,
    /// Suggested between two tracks of the list (#379). Never written as such, see `WrittenEntry`.
    Suggested,
}

/// In the manual queue, an origin other than `Manual` marks a track left through
/// "Previous", put back at the front so that "Next" returns to it: a new context discards it
/// (gitea#166: these tracks piled up and came before any new list).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredEntry", into = "WrittenEntry")]
pub(super) struct Entry {
    pub id: TrackId,
    pub origin: Origin,
    /// Index in `context` of a track that comes from it: the list may hold the same id several
    /// times (#384). `None` for the other origins, and in a queue saved by an older version.
    pub index: Option<usize>,
}

impl Entry {
    pub fn new(id: TrackId, origin: Origin) -> Self {
        Self {
            id,
            origin,
            index: None,
        }
    }

    pub fn from_context(id: TrackId, index: usize) -> Self {
        Self {
            index: Some(index),
            ..Self::new(id, Origin::Context)
        }
    }

    /// The context was replaced, or the cursor no longer points to this track.
    pub fn detach(&mut self) {
        *self = Self::new(self.id, Origin::Detached);
    }

    pub fn in_context(self) -> bool {
        self.origin == Origin::Context
    }

    /// Added by the user, as opposed to a track recalled by "Previous".
    pub fn queued_by_user(self) -> bool {
        self.origin == Origin::Manual
    }

    pub fn suggested(self) -> bool {
        self.origin == Origin::Suggested
    }
}

/// `Entry` as written. A suggestion is a detached track with one more field: a version from
/// before #379 would refuse a whole queue for an origin it does not know (playback handoff).
#[derive(Serialize)]
struct WrittenEntry {
    id: TrackId,
    origin: Origin,
    #[serde(skip_serializing_if = "Option::is_none")]
    index: Option<usize>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    suggested: bool,
}

impl From<Entry> for WrittenEntry {
    fn from(entry: Entry) -> Self {
        let suggested = entry.suggested();
        Self {
            id: entry.id,
            origin: if suggested {
                Origin::Detached
            } else {
                entry.origin
            },
            index: entry.index,
            suggested,
        }
    }
}

/// `Entry` as saved. Before 0.4.64: a plain id in the manual queue, and
/// `{id, from_context}` elsewhere (false = manual queue, without distinguishing a detached
/// track).
#[derive(Deserialize)]
#[serde(untagged)]
enum StoredEntry {
    Id(TrackId),
    Full {
        id: TrackId,
        origin: Option<Origin>,
        #[serde(default)]
        index: Option<usize>,
        #[serde(default)]
        from_context: bool,
        #[serde(default)]
        suggested: bool,
    },
}

impl From<StoredEntry> for Entry {
    fn from(s: StoredEntry) -> Self {
        match s {
            StoredEntry::Id(id) => Self::new(id, Origin::Manual),
            StoredEntry::Full {
                id,
                suggested: true,
                ..
            } => Self::new(id, Origin::Suggested),
            StoredEntry::Full {
                id,
                origin,
                index,
                from_context,
                suggested: false,
            } => {
                let legacy = if from_context {
                    Origin::Context
                } else {
                    Origin::Manual
                };
                Self {
                    index,
                    ..Self::new(id, origin.unwrap_or(legacy))
                }
            }
        }
    }
}
