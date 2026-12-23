//! Restore of the stored session, one at a time and shared by everyone who needs the session while
//! it runs (#310).

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::sync::watch;

use super::{Result, TidalError};

/// How a restore ended, `None` while it runs. `Arc`: an error cannot be cloned.
type Ended = Option<std::result::Result<(), Arc<TidalError>>>;

/// The last restore started, `None` before the first one.
#[derive(Default)]
pub(super) struct Restoring(Mutex<Option<watch::Receiver<Ended>>>);

enum Turn {
    Run(watch::Sender<Ended>),
    Join(watch::Receiver<Ended>),
}

impl Restoring {
    /// Waits for the restore in progress, otherwise runs `restore`. A failure is the answer of
    /// every caller that was waiting: each trying again in turn would take one more timeout per
    /// caller without a network. Whoever comes later tries again.
    pub(super) async fn run(&self, restore: impl Future<Output = Result<()>>) -> Result<()> {
        loop {
            match self.turn() {
                Turn::Run(ended) => {
                    let result = restore.await.map_err(Arc::new);
                    ended.send_replace(Some(result.clone()));
                    return result.map_err(TidalError::Shared);
                }
                Turn::Join(mut running) => {
                    // An error here: the caller that ran it is gone, without a result.
                    if let Ok(ended) = running.wait_for(Option::is_some).await {
                        return ended.clone().unwrap_or(Ok(())).map_err(TidalError::Shared);
                    }
                }
            }
        }
    }

    fn turn(&self) -> Turn {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // `has_changed` fails once the sender is dropped.
        let running = last
            .as_ref()
            .filter(|ended| ended.borrow().is_none() && ended.has_changed().is_ok());
        if let Some(running) = running {
            return Turn::Join(running.clone());
        }
        let (sender, receiver) = watch::channel(None);
        *last = Some(receiver);
        Turn::Run(sender)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use tokio::sync::oneshot;

    use super::Restoring;
    use crate::tidal::{Result, TidalError};

    fn unavailable() -> TidalError {
        TidalError::AuthUnavailable {
            status: 503,
            message: String::new(),
        }
    }

    /// Three callers, the first of which runs a restore that ends with `result` once all wait.
    async fn three(restoring: &Restoring, result: Result<()>) -> ([Result<()>; 3], u32) {
        let runs = Cell::new(0);
        let (end, told) = oneshot::channel::<()>();
        let (first, second, third, ()) = tokio::join!(
            restoring.run(async {
                runs.set(runs.get() + 1);
                let _ = told.await;
                result
            }),
            restoring.run(async {
                runs.set(runs.get() + 1);
                Ok(())
            }),
            restoring.run(async {
                runs.set(runs.get() + 1);
                Ok(())
            }),
            async { assert!(end.send(()).is_ok()) },
        );
        ([first, second, third], runs.get())
    }

    #[tokio::test]
    async fn a_failure_answers_everyone_who_was_waiting() {
        let restoring = Restoring::default();
        let (answers, runs) = three(&restoring, Err(unavailable())).await;
        assert_eq!(runs, 1);
        for answer in answers {
            let e = answer.expect_err("the restore failed");
            // Same message and same kind as the error itself.
            assert_eq!(e.to_string(), unavailable().to_string());
            assert!(e.is_network());
        }
        // Whoever comes later tries again.
        let (answers, runs) = three(&restoring, Ok(())).await;
        assert_eq!(runs, 1);
        assert!(answers.iter().all(Result::is_ok));
    }

    /// The caller that ran it is dropped: another one takes over, none waits forever.
    #[tokio::test]
    async fn an_abandoned_restore_is_run_by_another() {
        let restoring = Restoring::default();
        let ran = Cell::new(false);
        let abandoned = async {
            tokio::select! {
                biased;
                _ = restoring.run(std::future::pending()) => unreachable!("never ends"),
                () = tokio::task::yield_now() => {}
            }
        };
        let (_, answer) = tokio::join!(
            abandoned,
            restoring.run(async {
                ran.set(true);
                Err(unavailable())
            })
        );
        assert!(ran.get());
        assert!(answer.is_err());
    }
}
