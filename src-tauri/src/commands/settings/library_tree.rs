//! What is open in the library tree of the sidebar (#469, desktop). Pure logic: stored in
//! `UiSettings::library_tree`.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::pins::is_uuid;

/// Open folders remembered at most: the whole settings are saved each time one opens.
const MAX_FOLDERS: usize = 500;

/// Everything closed by default. A folder can stay open under closed playlists: it is found as it
/// was left.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[cfg_attr(
    test,
    derive(ts_rs::TS),
    ts(export, export_to = "../../src/lib/bindings/")
)]
pub struct LibraryTree {
    /// The tabs under Library.
    pub open: bool,
    /// The folders and playlists under Playlists.
    pub playlists: bool,
    /// Ids of the open playlist folders. They belong to the account.
    pub folders: Vec<String>,
}

impl LibraryTree {
    /// Without what is not a folder id nor the duplicates: which folders are open is not worth
    /// refusing the settings they are saved with.
    pub(super) fn normalize(mut self) -> Self {
        let mut seen = HashSet::new();
        self.folders
            .retain(|id| is_uuid(id) && seen.insert(id.clone()));
        self.folders.truncate(MAX_FOLDERS);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = "ff035142-e782-4731-899a-c815500743c5";

    #[test]
    fn closed_until_something_was_opened() {
        let read: LibraryTree = serde_json::from_str("{}").unwrap();
        assert_eq!(read, LibraryTree::default());
        assert!(!read.open && !read.playlists && read.folders.is_empty());
    }

    #[test]
    fn keeps_each_folder_once_and_nothing_else() {
        let tree = LibraryTree {
            open: true,
            playlists: true,
            folders: [FOLDER, "root", FOLDER, ""].map(String::from).into(),
        };
        let tree = tree.normalize();
        assert!(tree.open && tree.playlists);
        assert_eq!(tree.folders, [FOLDER]);
    }

    #[test]
    fn does_not_grow_without_end() {
        let folders = (0..MAX_FOLDERS + 1)
            .map(|i| format!("{i:08x}-e782-4731-899a-c815500743c5"))
            .collect();
        let tree = LibraryTree {
            folders,
            ..LibraryTree::default()
        };
        assert_eq!(tree.normalize().folders.len(), MAX_FOLDERS);
    }
}
