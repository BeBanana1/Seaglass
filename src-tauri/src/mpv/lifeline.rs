//! macOS equivalent of the Job Object (#371): mpv quits when the app goes away, crashes included.
//!
//! macOS has neither Job Objects nor `PR_SET_PDEATHSIG`, but mpv quits by itself when the
//! connection of `--input-ipc-client` closes. Its standard input is one end of a socket pair, the
//! app holds the other: the kernel closes it with the process, however it ends. The commands do
//! not go through it, they keep the socket of `--input-ipc-server`.
//!
//! Unlike a Job Object, it takes an mpv that still runs its own code: a frozen one would stay.
//!
//! Also compiled for the tests on Linux, where the same code runs: macOS runners are scarce.

use std::io::Write;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::Stdio;

use tokio::process::Command;

/// The app's end of the connection: mpv quits once it is dropped.
pub struct Lifeline {
    _ours: UnixStream,
}

impl Lifeline {
    /// Ties the mpv that `cmd` will start to the returned value.
    pub fn attach(cmd: &mut Command) -> std::io::Result<Self> {
        let (mut ours, theirs) = UnixStream::pair()?;
        // Read by mpv once started. Without it, mpv would send all its events here too, for nobody.
        ours.write_all(b"{\"command\":[\"disable_event\",\"all\"]}\n")?;
        cmd.arg("--input-ipc-client=fd://0")
            .stdin(Stdio::from(OwnedFd::from(theirs)));
        Ok(Self { _ours: ours })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::process::Child;

    use super::*;

    /// Runs `cmd` tied to a lifeline, then drops it: the child lives until then, not after.
    async fn lives_as_long_as_the_lifeline(mut cmd: Command) {
        let lifeline = Lifeline::attach(&mut cmd).unwrap();
        let mut child: Child = cmd.kill_on_drop(true).spawn().unwrap();
        // The command holds the child's end too.
        drop(cmd);
        let early = tokio::time::timeout(Duration::from_secs(1), child.wait()).await;
        assert!(early.is_err(), "ended while the app holds the connection");
        drop(lifeline);
        let status = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
        assert!(status.expect("still running").unwrap().success());
    }

    /// `cat` stands in for mpv: it also ends when its standard input closes.
    #[tokio::test]
    async fn the_child_ends_with_the_connection() {
        let mut cmd = Command::new("sh");
        // mpv's option becomes `$0`, unused.
        cmd.args(["-c", "cat > /dev/null"]);
        lives_as_long_as_the_lifeline(cmd).await;
    }

    /// The same with the `mpv` in `PATH`.
    /// `cargo test live_lifeline -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "starts a real mpv"]
    async fn live_lifeline() {
        let mut cmd = Command::new("mpv");
        cmd.args(["--no-config", "--idle=yes", "--no-video", "--no-terminal"]);
        lives_as_long_as_the_lifeline(cmd).await;
    }
}
