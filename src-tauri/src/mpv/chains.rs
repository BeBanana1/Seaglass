//! The `af` chains of the files in mpv's window, as the engine last left them (#364).
//!
//! mpv changes a gain without a click through `af-command`, but the file's `af` option keeps
//! the old one, and mpv rebuilds its filters from the option: after a seek, when a track
//! loops, when the output is opened again. Setting the option right away would click, even
//! with the gains already heard. So it is left behind, and caught up at those moments, where
//! the sound is cut anyway. Pure tested logic; `mpv::engine` sends the commands.

use serde_json::Value;

use super::filters::{Stage, af_value, chain, gain_commands};
use crate::engine::Op;

#[derive(Debug, Default)]
pub struct Chains {
    /// `af` option of the file being played.
    option: Vec<Stage>,
    /// What it plays with, gains changed since included.
    heard: Vec<Stage>,
    next: Option<Vec<Stage>>,
    /// File of the last `Op::Play`, until its `start-file`: a command sent before that could
    /// still reach the file it replaces.
    opening: Option<Entry>,
}

/// Id mpv gave the playlist entry, if it did.
type Entry = Option<i64>;

impl Chains {
    /// Operations that change the window.
    pub fn apply(&mut self, op: &Op) {
        match op {
            Op::Play { filters, .. } => {
                self.set(chain(filters));
                self.next = None;
            }
            Op::Preload { filters, .. } => self.next = Some(chain(filters)),
            Op::RemoveNext => self.next = None,
            Op::Stop | Op::Interrupt { .. } => *self = Self::default(),
            _ => {}
        }
    }

    /// mpv moved to the preloaded file.
    pub fn advanced(&mut self) {
        if let Some(next) = self.next.take() {
            self.set(next);
        }
    }

    /// `Op::Play` was accepted: the file is `entry`.
    pub fn opening(&mut self, entry: Entry) {
        self.opening = Some(entry);
    }

    pub fn is_opening(&self) -> bool {
        self.opening.is_some()
    }

    /// `start-file`: a file starts, with the gains of its option.
    pub fn started(&mut self, entry: Entry) {
        match self.opening {
            // The one asked for: the gains set since `Op::Play` are its own.
            Some(asked) if asked == entry || asked.is_none() || entry.is_none() => {
                self.opening = None;
            }
            // An older one, replaced before its event was read.
            Some(_) => {}
            // The preloaded one: gains changed live belong to the file before.
            None => self.heard.clone_from(&self.option),
        }
    }

    /// Commands that take the file being played to `target`, `None` if its chain has to be
    /// replaced.
    pub fn commands_to(&self, target: &[Stage]) -> Option<Vec<Value>> {
        gain_commands(&self.heard, target)
    }

    /// Gains changed by `commands_to`, or to be given to the file once it starts: the option is
    /// behind.
    pub fn heard(&mut self, chain: Vec<Stage>) {
        self.heard = chain;
    }

    /// Chain set through the option.
    pub fn set(&mut self, chain: Vec<Stage>) {
        self.heard.clone_from(&chain);
        self.option = chain;
    }

    /// Value the option needs to catch up, `None` if it is not behind or if its file has not
    /// started. Behind until `caught_up`: a refused command is tried again next time.
    pub fn behind(&self) -> Option<String> {
        (!self.is_opening() && self.option != self.heard).then(|| af_value(&self.heard))
    }

    /// mpv accepted the value of `behind`.
    pub fn caught_up(&mut self) {
        self.option.clone_from(&self.heard);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::engine::Filters;
    use crate::mpv::filters::tests::hd600;

    /// HD 600 profile with another gain for its first filter.
    fn filters(gain: f64) -> Filters {
        let mut profile = (*hd600()).clone();
        profile.filters[0].gain = gain;
        Filters {
            gain: None,
            eq: Some(Arc::new(profile)),
        }
    }

    fn play(gain: f64) -> Op {
        Op::Play {
            url: "a".into(),
            start: 0.0,
            filters: filters(gain),
        }
    }

    fn preload(gain: f64) -> Op {
        Op::Preload {
            url: "b".into(),
            filters: filters(gain),
            media: None,
        }
    }

    fn follow(chains: &mut Chains, gain: f64) -> usize {
        let to = chain(&filters(gain));
        let sent = chains.commands_to(&to).expect("same filters").len();
        chains.heard(to);
        sent
    }

    #[test]
    fn the_option_catches_up_once_mpv_accepted_it() {
        let mut chains = Chains::default();
        chains.apply(&play(1.0));
        assert_eq!(chains.behind(), None);
        assert_eq!(follow(&mut chains, 2.0), 1);
        assert_eq!(follow(&mut chains, 2.0), 0, "already heard");
        let value = chains.behind().expect("behind");
        assert!(
            value.contains("bass=f=105.0:t=q:w=0.700:r=f64:g=2.00"),
            "{value}"
        );
        assert_eq!(chains.behind(), Some(value), "refused: still behind");
        chains.caught_up();
        assert_eq!(chains.behind(), None);
    }

    #[test]
    fn a_gain_set_before_the_file_starts_is_for_that_file() {
        for (asked, started) in [(Some(7), Some(7)), (None, Some(7)), (Some(7), None)] {
            let mut chains = Chains::default();
            chains.apply(&play(1.0));
            chains.opening(asked);
            assert!(chains.is_opening());
            chains.heard(chain(&filters(2.0)));
            assert_eq!(chains.behind(), None, "the file before may still be there");
            chains.started(started);
            assert!(!chains.is_opening());
            let value = chains.behind().expect("to be given to the file");
            assert!(value.contains(":g=2.00"), "{value}");
        }
    }

    #[test]
    fn a_replaced_file_that_starts_late_changes_nothing() {
        let mut chains = Chains::default();
        chains.apply(&play(1.0));
        chains.opening(Some(7));
        chains.apply(&play(3.0));
        chains.opening(Some(8));
        chains.heard(chain(&filters(4.0)));
        chains.started(Some(7));
        assert!(chains.is_opening());
        assert_eq!(chains.behind(), None);
        chains.started(Some(8));
        assert!(chains.behind().is_some_and(|v| v.contains(":g=4.00")));

        chains.opening(Some(9));
        chains.apply(&Op::Stop);
        assert!(!chains.is_opening());
    }

    #[test]
    fn a_gain_set_live_stays_with_its_file() {
        let mut chains = Chains::default();
        chains.apply(&play(1.0));
        chains.apply(&preload(1.0));
        follow(&mut chains, 2.0);
        // `start-file` of the next track, then `playlist-pos`: nothing to catch up, the new
        // file has its own option.
        chains.started(Some(2));
        assert_eq!(chains.behind(), None);
        chains.advanced();
        assert_eq!(chains.behind(), None);
        assert_eq!(
            follow(&mut chains, 2.0),
            1,
            "still to be set on the new file"
        );
    }

    #[test]
    fn a_removed_or_replaced_track_is_forgotten() {
        let mut chains = Chains::default();
        chains.apply(&play(1.0));
        chains.apply(&preload(5.0));
        chains.apply(&Op::RemoveNext);
        chains.advanced();
        assert_eq!(follow(&mut chains, 1.0), 0, "still the first file");

        chains.apply(&preload(5.0));
        chains.apply(&play(3.0));
        chains.advanced();
        assert_eq!(
            follow(&mut chains, 3.0),
            0,
            "a late `playlist-pos` changes nothing"
        );

        chains.apply(&Op::Stop);
        assert_eq!(chains.commands_to(&chain(&filters(3.0))), None);
    }
}
