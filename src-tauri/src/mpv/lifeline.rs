//! macOS equivalent of the Job Object (#371): mpv quits when the app goes away, crashes included.
//!
//! macOS has neither Job Objects nor `PR_SET_PDEATHSIG`, but mpv quits by itself when the
//! connection of `--input-ipc-client` closes. Its standard input is one end of a socket pair, the
//! app holds the other: the kernel closes it with the process, however it ends. The commands do
//! not go through it, they keep the socket of `--input-ipc-server`.
//!
//! Unlike a Job Object, it takes an mpv that still runs its own code: a frozen one would stay.

use std::io::Write;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::Stdio;
use std::sync::{Mutex, PoisonError};

use tokio::process::Command;

/// The app's end for the current mpv. Replaced on every launch, which ends the former mpv if it
/// was still there.
static HELD: Mutex<Option<UnixStream>> = Mutex::new(None);

/// Ties the mpv that `cmd` will start to the life of the app.
pub fn attach(cmd: &mut Command) -> std::io::Result<()> {
    let (mut ours, theirs) = UnixStream::pair()?;
    // Read by mpv once started. Without it, mpv would send all its events here too, for nobody.
    ours.write_all(b"{\"command\":[\"disable_event\",\"all\"]}\n")?;
    cmd.arg("--input-ipc-client=fd://0")
        .stdin(Stdio::from(OwnedFd::from(theirs)));
    hold(Some(ours));
    Ok(())
}

fn hold(end: Option<UnixStream>) {
    *HELD.lock().unwrap_or_else(PoisonError::into_inner) = end;
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// `cat` stands in for mpv: it also ends when its standard input closes. The real one is
    /// tried by `scripts/macos-smoke.sh`.
    #[tokio::test]
    async fn the_child_ends_with_the_connection() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "cat > /dev/null"]).kill_on_drop(true);
        attach(&mut cmd).unwrap();
        let mut child = cmd.spawn().unwrap();
        // The command holds the child's end too.
        drop(cmd);
        let early = tokio::time::timeout(Duration::from_millis(300), child.wait()).await;
        assert!(early.is_err(), "ended while the app holds the connection");
        hold(None);
        let status = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
        assert!(status.expect("still running").unwrap().success());
    }
}
