//! Recording a title names: live, instrumental, remix… (#403). Pure logic, tested.

use std::collections::BTreeSet;

use super::meta::decorations;
use crate::text::{fold, words};

/// Words that name another recording than the plain title, with the kind they stand for. The others
/// ("Remaster", "Radio Edit", "Mono", "From …") are left out: the same song, or a length that tells.
const KINDS: [(&str, &str); 23] = [
    ("live", "live"),
    ("unplugged", "live"),
    ("en vivo", "live"),
    ("ao vivo", "live"),
    ("en concert", "live"),
    ("instrumental", "instrumental"),
    ("instrumentale", "instrumental"),
    ("karaoke", "karaoke"),
    ("a cappella", "a cappella"),
    ("acappella", "a cappella"),
    ("acapella", "a cappella"),
    ("acoustic", "acoustic"),
    ("acoustique", "acoustic"),
    ("acustico", "acoustic"),
    ("remix", "remix"),
    ("remixed", "remix"),
    ("rmx", "remix"),
    ("demo", "demo"),
    ("sped up", "sped up"),
    ("slowed", "slowed"),
    ("rerecorded", "re-recorded"),
    ("re recorded", "re-recorded"),
    ("taylors version", "re-recorded"),
];

/// Kinds of recording named by the decorations of `title` and by `version`, TIDAL's own field.
/// Never by the title itself: "Live Forever" is not a live version.
pub fn kinds(title: &str, version: Option<&str>) -> BTreeSet<&'static str> {
    let version = version.unwrap_or_default();
    kinds_in(&format!("{} {version}", decorations(title)))
}

/// Kinds of recording named by `text`, already known to be a decoration.
pub fn kinds_in(text: &str) -> BTreeSet<&'static str> {
    let named = format!(" {} ", words(&fold(text)));
    KINDS
        .iter()
        .filter(|(word, _)| named.contains(&format!(" {word} ")))
        .map(|(_, kind)| *kind)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foreign::strip_decorations;

    fn named(title: &str) -> Vec<&'static str> {
        kinds(title, None).into_iter().collect()
    }

    #[test]
    fn the_decorations_name_the_recording() {
        for (title, kind) in [
            ("Song - Instrumental", "instrumental"),
            ("Song (Instrumental)", "instrumental"),
            ("Song [Live at Wembley]", "live"),
            ("Song - Live / Remastered 2004", "live"),
            ("Song - MTV Unplugged Version", "live"),
            ("Song (DJ X Remix)", "remix"),
            ("Song (feat. Y) [DJ X Remix]", "remix"),
            ("Song feat. Y - DJ X Remix", "remix"),
            ("Song (Version Démo)", "demo"),
            ("Song (Taylor’s Version)", "re-recorded"),
        ] {
            assert_eq!(named(title), [kind], "{title}");
        }
        assert_eq!(named("Song - Live Acoustic"), ["acoustic", "live"]);
        // The brackets of a guest may hold the version, or be inside those of the version.
        assert_eq!(named("Song (feat. X (Live))"), ["live"]);
        assert_eq!(named("Song (DJ X [feat. Live] Remix)"), ["remix"]);
        assert_eq!(kinds("Song", Some("Live")), kinds("Song (Live)", None));
        assert_eq!(kinds("Song (Live)", Some("Live")).len(), 1);
    }

    /// Each word of `KINDS` is read after a "-" too, and leaves the title bare.
    #[test]
    fn every_kind_is_a_suffix() {
        for (word, kind) in KINDS {
            let title = format!("Song - {}", word.to_uppercase());
            assert_eq!(named(&title), [kind], "{title}");
            assert_eq!(strip_decorations(&title), "Song", "{title}");
        }
        for (title, kind) in [
            ("Song - Démo", "demo"),
            ("Song - Re-Recorded", "re-recorded"),
            ("Song - Acústico", "acoustic"),
            ("Song - Taylor's Version", "re-recorded"),
        ] {
            assert_eq!(named(title), [kind], "{title}");
            assert_eq!(strip_decorations(title), "Song", "{title}");
        }
    }

    #[test]
    fn the_same_recording_has_no_kind() {
        for title in [
            "Live Forever",
            "Instrumental",
            "Hey - You",
            "Alive (Olive Edit)",
            "Dreams - 2004 Remaster",
            "Get Lucky (Radio Edit)",
            "Strobe (Original Mix)",
            "Danger Zone - From \"Top Gun\" Original Soundtrack",
            // The band Live, not a concert.
            "Song (feat. Live)",
            "Song (with Live)",
        ] {
            assert!(named(title).is_empty(), "{title}");
        }
    }
}
