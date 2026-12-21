//! Size of the batches a send queue posts (scrobblers, TIDAL's play log, #269): a batch
//! refused as a whole is retried one entry at a time until the faulty entry is found and
//! dropped, without bouncing back to the full size on the first valid entry.

/// Keeps batch size at `1` while isolating a faulty entry from a rejected batch instead of
/// bouncing back to `max` on the very first valid entry.
pub(crate) struct BatchSizing {
    max: usize,
    size: usize,
    isolating: usize,
}

impl BatchSizing {
    pub(crate) fn new(max: usize) -> Self {
        Self {
            max,
            size: max,
            isolating: 0,
        }
    }

    pub(crate) fn size(&self) -> usize {
        self.size
    }

    pub(crate) fn on_ok(&mut self, sent_len: usize) {
        if self.isolating > 0 {
            self.isolating = self.isolating.saturating_sub(sent_len);
            if self.isolating == 0 {
                self.size = self.max;
            }
        }
    }

    /// Returns `true` when the rejected payload was already a single entry and should be dropped.
    pub(crate) fn on_rejected(&mut self, sent_len: usize) -> bool {
        if sent_len > 1 {
            self.size = 1;
            self.isolating = sent_len;
            false
        } else {
            self.isolating = 0;
            self.size = self.max;
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_sizing_stays_at_one_until_faulty_entry_is_dropped() {
        let mut sizing = BatchSizing::new(50);
        assert_eq!(sizing.size(), 50);

        // Batch of 50 rejected: drops to 1 for up to 50 entries.
        assert!(!sizing.on_rejected(50));
        assert_eq!(sizing.size(), 1);

        // Preceding valid entries do not restore batch size early.
        for _ in 0..39 {
            sizing.on_ok(1);
            assert_eq!(sizing.size(), 1);
        }

        // Faulty entry at index 39 is rejected and dropped, restoring full batch size.
        assert!(sizing.on_rejected(1));
        assert_eq!(sizing.size(), 50);
    }

    #[test]
    fn batch_sizing_restores_after_isolated_window_if_all_succeed() {
        let mut sizing = BatchSizing::new(50);
        assert!(!sizing.on_rejected(3));
        assert_eq!(sizing.size(), 1);
        sizing.on_ok(1);
        sizing.on_ok(1);
        assert_eq!(sizing.size(), 1);
        sizing.on_ok(1);
        assert_eq!(sizing.size(), 50);
    }
}
