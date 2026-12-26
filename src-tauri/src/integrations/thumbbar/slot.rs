//! A value of the main thread that a window message can ask for, or end, while it is in use: a call
//! to the taskbar dispatches messages to the same thread.

use std::cell::{Cell, RefCell};

pub(super) struct Slot<T> {
    value: RefCell<Option<T>>,
    /// Cleared while in use: goes at the end of that use (#352).
    cleared: Cell<bool>,
}

impl<T> Slot<T> {
    pub(super) const fn new() -> Self {
        Self {
            value: RefCell::new(None),
            cleared: Cell::new(false),
        }
    }

    /// Does nothing while the value is in use.
    pub(super) fn set(&self, value: T) {
        if let Ok(mut slot) = self.value.try_borrow_mut() {
            *slot = Some(value);
        }
    }

    /// Runs `f` on the value; skipped if there is none or if it is in use.
    pub(super) fn with(&self, f: impl FnOnce(&mut T)) {
        let Ok(mut slot) = self.value.try_borrow_mut() else {
            return;
        };
        if let Some(value) = slot.as_mut() {
            f(value);
        }
        drop(slot);
        if self.cleared.take() {
            self.clear();
        }
    }

    /// Drops the value, at the end of its use if there is one under way.
    pub(super) fn clear(&self) {
        // Dropped once the slot is free again: dropping may dispatch messages too.
        let value = match self.value.try_borrow_mut() {
            Ok(mut slot) => slot.take(),
            Err(_) => {
                self.cleared.set(true);
                None
            }
        };
        drop(value);
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;

    #[test]
    fn a_value_cleared_while_in_use_goes_afterwards() {
        let slot = Slot::new();
        let value = Rc::new(());
        slot.set(Rc::clone(&value));
        slot.with(|_| {
            slot.with(|_| panic!("in use"));
            slot.clear();
            assert_eq!(Rc::strong_count(&value), 2, "still in use");
        });
        assert_eq!(Rc::strong_count(&value), 1);
        slot.with(|_| panic!("cleared"));
        // The slot serves again.
        slot.set(Rc::clone(&value));
        slot.with(|_| {});
        assert_eq!(Rc::strong_count(&value), 2);
        slot.clear();
        assert_eq!(Rc::strong_count(&value), 1);
    }
}
