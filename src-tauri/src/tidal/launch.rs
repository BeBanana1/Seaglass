//! Restore of the session started at launch (#310), shared by everyone who asks for the session
//! while it runs.

use std::future::Future;
use std::sync::{Arc, OnceLock};

use tauri::async_runtime;
use tokio::sync::watch;

use super::{Result, TidalError};

/// How the restore ended, `None` while it runs. `Arc`: an error cannot be cloned.
type Ended = Option<std::result::Result<(), Arc<TidalError>>>;

/// Empty until the restore starts.
#[derive(Default)]
pub(super) struct LaunchRestore(OnceLock<watch::Receiver<Ended>>);

impl LaunchRestore {
    /// Runs `restore` in the background, once.
    pub(super) fn start(&self, restore: impl Future<Output = Result<()>> + Send + 'static) {
        let (ended, receiver) = watch::channel(None);
        if self.0.set(receiver).is_ok() {
            async_runtime::spawn(async move {
                ended.send_replace(Some(restore.await.map_err(Arc::new)));
            });
        }
    }

    /// Waits for the restore if it still runs. Its failure is then the answer of every caller:
    /// each trying again in turn would take one more timeout per caller without a network.
    /// `Ok` if it already ended, even badly: up to the caller to try again.
    pub(super) async fn wait(&self) -> Result<()> {
        let running = self.0.get().filter(|ended| ended.borrow().is_none());
        let Some(mut running) = running.cloned() else {
            return Ok(());
        };
        // An error here: the restore panicked, without a result.
        let ended = running.wait_for(Option::is_some).await;
        match ended.map(|ended| ended.clone()) {
            Ok(Some(Err(e))) => Err(TidalError::Shared(e)),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::oneshot;

    use super::LaunchRestore;
    use crate::tidal::{Result, TidalError};

    /// A restore that ends with `result` once told to.
    fn started(result: Result<()>) -> (LaunchRestore, oneshot::Sender<()>) {
        let launch = LaunchRestore::default();
        let (end, told) = oneshot::channel();
        launch.start(async move {
            let _ = told.await;
            result
        });
        (launch, end)
    }

    fn unavailable() -> TidalError {
        TidalError::AuthUnavailable {
            status: 503,
            message: String::new(),
        }
    }

    #[tokio::test]
    async fn a_failure_answers_everyone_who_was_waiting() {
        let (launch, end) = started(Err(unavailable()));
        let (first, second, told) =
            tokio::join!(launch.wait(), launch.wait(), async { end.send(()) });
        assert!(told.is_ok());
        for waited in [first, second] {
            let e = waited.expect_err("the restore failed");
            // Same message and same kind as the error itself.
            assert_eq!(e.to_string(), unavailable().to_string());
            assert!(e.is_network());
        }
        // Whoever comes later tries again.
        assert!(launch.wait().await.is_ok());
    }

    #[tokio::test]
    async fn a_success_lets_everyone_through() {
        let (launch, end) = started(Ok(()));
        let (first, second, told) =
            tokio::join!(launch.wait(), launch.wait(), async { end.send(()) });
        assert!(told.is_ok() && first.is_ok() && second.is_ok());
    }

    #[tokio::test]
    async fn no_one_waits_for_a_restore_that_never_ends() {
        assert!(LaunchRestore::default().wait().await.is_ok());
        let launch = LaunchRestore::default();
        launch.start(async { panic!("expected by the test") });
        assert!(launch.wait().await.is_ok());
    }
}
