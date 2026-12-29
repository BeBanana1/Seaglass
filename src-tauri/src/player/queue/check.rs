//! Queue received from another device (playback handoff, gitea#414): checked before being given
//! to the actor, which indexes `context[order[pos]]` without checking again.

use std::collections::HashSet;

use super::{HISTORY_MAX, MANUAL_MAX, Queue};

/// Most context tracks accepted (a 10,000-track playlist goes through).
const MAX_CONTEXT: usize = 20_000;

impl Queue {
    /// Checks structural invariants (`context` / `order` permutation, `pos`) on a queue restored
    /// from SQLite so corrupt JSON cannot panic on indexing, and updates what an older version
    /// wrote. A manual queue or a history that is too long is only cut down: losing the whole
    /// queue for it would be worse (#350).
    pub fn sanitize_restored(&mut self) -> bool {
        if self.context.len() > MAX_CONTEXT {
            return false;
        }
        if self.order.len() != self.context.len() {
            return false;
        }
        let mut seen = HashSet::with_capacity(self.order.len());
        if !self
            .order
            .iter()
            .all(|&i| i < self.context.len() && seen.insert(i))
        {
            return false;
        }
        if self.pos >= self.order.len().max(1) {
            return false;
        }
        if self.history.len() > HISTORY_MAX {
            let extra = self.history.len() - HISTORY_MAX;
            self.history.drain(..extra);
        }
        self.manual.truncate(MANUAL_MAX);
        self.suggestions.sanitize();
        self.migrate_suggests();
        true
    }

    /// The queue if it is consistent and has a current track, otherwise `None`. The history and the
    /// manual queue are cut down to their usual size and the "Played from" source cleaned (`is_uuid` comes
    /// from the commands, which validate the input).
    pub fn received(mut self, is_uuid: impl Fn(&str) -> bool) -> Option<Self> {
        self.current?;
        if !self.sanitize_restored() {
            return None;
        }
        self.source = self.source.take().and_then(|s| s.sanitize(&is_uuid));
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::tidal::models::TrackId;

    fn ids(range: std::ops::Range<u64>) -> Vec<TrackId> {
        range.map(TrackId).collect()
    }

    fn playing() -> Queue {
        let mut rng = StdRng::seed_from_u64(1);
        let mut q = Queue::default();
        q.set_context(ids(1..6), 2, None, &mut rng);
        q.add_to_queue(TrackId(42));
        q
    }

    fn any_uuid(_: &str) -> bool {
        true
    }

    #[test]
    fn a_consistent_queue_is_accepted_unchanged() {
        let q = playing();
        assert_eq!(q.clone().received(any_uuid), Some(q));
    }

    #[test]
    fn a_shuffled_queue_survives_the_round_trip() {
        let mut rng = StdRng::seed_from_u64(7);
        let mut q = playing();
        q.set_shuffle(true, &mut rng);
        let json = serde_json::to_string(&q).unwrap();
        let back: Queue = serde_json::from_str(&json).unwrap();
        assert_eq!(back.received(any_uuid), Some(q));
    }

    #[test]
    fn nothing_playing_is_refused() {
        assert_eq!(Queue::default().received(any_uuid), None);
    }

    #[test]
    fn a_broken_order_is_refused() {
        let mut q = playing();
        q.order[0] = 99;
        assert_eq!(q.received(any_uuid), None);

        let mut q = playing();
        q.order[1] = q.order[0];
        assert_eq!(q.received(any_uuid), None);

        let mut q = playing();
        q.order.pop();
        assert_eq!(q.received(any_uuid), None);

        let mut q = playing();
        q.pos = q.order.len();
        assert_eq!(q.received(any_uuid), None);
    }

    #[test]
    fn oversized_queues_are_refused_and_history_trimmed() {
        let mut q = playing();
        q.context = ids(0..MAX_CONTEXT as u64 + 1);
        q.order = (0..q.context.len()).collect();
        assert_eq!(q.received(any_uuid), None);

        let mut q = playing();
        for i in 0..HISTORY_MAX as u64 + 10 {
            q.history.push(super::super::Entry::new(
                TrackId(i),
                super::super::Origin::Detached,
            ));
        }
        let q = q.received(any_uuid).unwrap();
        assert_eq!(q.history.len(), HISTORY_MAX);
        assert_eq!(
            q.history.last().map(|e| e.id),
            Some(TrackId(HISTORY_MAX as u64 + 9))
        );
    }

    #[test]
    fn an_oversized_manual_queue_is_cut_down() {
        let mut q = playing();
        q.manual = (0..MANUAL_MAX as u64 + 3)
            .map(|i| super::super::Entry::new(TrackId(i), super::super::Origin::Manual))
            .collect();
        let q = q.received(any_uuid).unwrap();
        assert_eq!(q.manual.len(), MANUAL_MAX);
        assert_eq!(q.manual.front().map(|e| e.id), Some(TrackId(0)));
    }

    #[test]
    fn a_bad_source_is_dropped() {
        let mut q = playing();
        q.source = Some(crate::player::PlaySource::Playlist {
            uuid: "pas-un-uuid".into(),
            title: "Mix".into(),
        });
        let q = q.received(|_| false).unwrap();
        assert_eq!(q.source, None);
    }
}
