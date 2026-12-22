//! The track preloaded after the current one (entry 1 of the engine's window), apart from
//! `Player` to be tested. The engine moves on by itself: it may already play that track when the
//! queue stops wanting it (#289).

#[derive(Debug, Default)]
pub(super) enum NextSlot<T> {
    #[default]
    Empty,
    /// Waits in the engine.
    Loaded(T),
    /// The engine started it; its `Advanced` is on its way.
    Started(T),
    /// No longer wanted: removed from the engine, which may have moved to it before that.
    Removed,
}

/// What an `Event::Advanced` means.
#[derive(Debug, PartialEq)]
pub(super) enum Advance<T> {
    To(T),
    /// The engine plays a track the queue no longer wants.
    Unwanted,
    /// Late echo of a window replaced since.
    Stale,
}

/// What removing the preloaded track found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Removal {
    Nothing,
    Waiting,
    /// Too late, the engine plays it.
    Started,
}

impl<T> NextSlot<T> {
    pub(super) fn is_loaded(&self) -> bool {
        matches!(self, Self::Loaded(_) | Self::Started(_))
    }

    /// The engine starts a file it was not just asked to play: the preloaded one. `true` if it
    /// had been removed: its `Advanced` may never come (alone in mpv's playlist, its index is 0
    /// again).
    pub(super) fn on_started(&mut self) -> bool {
        match std::mem::take(self) {
            Self::Loaded(next) => *self = Self::Started(next),
            other => *self = other,
        }
        matches!(self, Self::Removed)
    }

    pub(super) fn remove(&mut self) -> Removal {
        let removal = match self {
            Self::Empty | Self::Removed => return Removal::Nothing,
            Self::Loaded(_) => Removal::Waiting,
            Self::Started(_) => Removal::Started,
        };
        *self = Self::Removed;
        removal
    }

    pub(super) fn advance(&mut self) -> Advance<T> {
        match std::mem::take(self) {
            Self::Loaded(next) | Self::Started(next) => Advance::To(next),
            Self::Removed => Advance::Unwanted,
            Self::Empty => Advance::Stale,
        }
    }

    /// The engine's window was replaced or emptied.
    pub(super) fn forget(&mut self) {
        *self = Self::Empty;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_engine_moves_to_the_preloaded_track() {
        let mut slot = NextSlot::Loaded("b");
        assert!(slot.is_loaded());
        assert!(!slot.on_started());
        assert!(slot.is_loaded(), "until `Advanced`");
        assert_eq!(slot.advance(), Advance::To("b"));
        assert_eq!(slot.advance(), Advance::Stale);
        // Media3 only reports the move.
        assert_eq!(NextSlot::Loaded("b").advance(), Advance::To("b"));
    }

    #[test]
    fn removed_in_time() {
        let mut slot = NextSlot::Loaded("b");
        assert_eq!(slot.remove(), Removal::Waiting);
        assert!(!slot.is_loaded());
        assert_eq!(slot.remove(), Removal::Nothing);
        slot.forget();
        assert!(!slot.on_started());
        assert_eq!(slot.advance(), Advance::Stale);
    }

    #[test]
    fn removed_just_as_the_engine_moves_to_it() {
        // `Started` comes after the removal.
        let mut slot = NextSlot::Loaded("b");
        assert_eq!(slot.remove(), Removal::Waiting);
        assert!(slot.on_started());
        assert_eq!(slot.advance(), Advance::Unwanted);
        assert_eq!(slot.advance(), Advance::Stale, "handled once");
        // It came before.
        let mut slot = NextSlot::Loaded("b");
        assert!(!slot.on_started());
        assert_eq!(slot.remove(), Removal::Started);
        assert_eq!(slot.advance(), Advance::Unwanted);
    }
}
