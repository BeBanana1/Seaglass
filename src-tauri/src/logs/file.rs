//! Log on disk (gitea#192): `seaglass.log` in the app's log folder, in addition to
//! the standard output (lost on Android and in an installed build).
//!
//! The previous launch becomes `seaglass.old.log` at startup; beyond
//! `MAX_BYTES`, the current log goes there too (Android keeps the process for days).
//! URL parameters are masked (a stream URL is signed), and so are the tunnel's identifier on the
//! relay and the session's user name in paths (`redact`).

use std::cell::Cell;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tracing_subscriber::fmt::MakeWriter;

pub const LOG_FILE: &str = "seaglass.log";
pub const OLD_LOG_FILE: &str = "seaglass.old.log";
const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// Written before trying again after a rotation that failed (an antivirus holding the old log, a
/// read-only folder): trying at every line would slow the app down and lose them (#350).
const RETRY_BYTES: u64 = 256 * 1024;
/// A log that still cannot be rotated stops growing there.
const GIVE_UP_BYTES: u64 = 4 * MAX_BYTES;

struct Sink {
    dir: PathBuf,
    file: Option<File>,
    written: u64,
    /// `written` from which to rotate.
    rotate_at: u64,
}

impl Sink {
    /// `rotate`, or the same file for a while longer if that fails.
    fn rotate(&mut self) {
        // Close the current handle first: Windows refuses renaming an open file.
        self.file = None;
        match rotate(&self.dir) {
            Ok(file) => {
                self.file = Some(file);
                self.written = 0;
                self.rotate_at = MAX_BYTES;
            }
            Err(_) => {
                self.file = (self.written < GIVE_UP_BYTES)
                    .then(|| {
                        OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(self.dir.join(LOG_FILE))
                            .ok()
                    })
                    .flatten();
                self.rotate_at = self.written + RETRY_BYTES;
            }
        }
    }

    fn write(&mut self, line: &str) {
        if self.written >= self.rotate_at {
            self.rotate();
        }
        // Counted even without a file: the next rotation opens it again.
        self.written += line.len() as u64;
        if let Some(file) = self.file.as_mut() {
            // No buffer: with `panic = "abort"`, nothing written must stay in memory.
            let _ = file.write_all(line.as_bytes());
        }
    }
}

static SINK: Mutex<Option<Sink>> = Mutex::new(None);

thread_local! {
    /// True during a write: a panic in `write` (hook included) does not go back through
    /// the lock it already holds.
    static WRITING: Cell<bool> = const { Cell::new(false) };
}

struct WritingGuard;

impl Drop for WritingGuard {
    fn drop(&mut self) {
        WRITING.with(|w| w.set(false));
    }
}

/// Opens this launch's log; until then, only the standard output receives the lines. Returns the
/// name of the file where the previous launch's lines are: its log, if it could not be put aside
/// (#457, an antivirus holding it), goes on with this launch's.
pub fn open(dir: &Path) -> io::Result<&'static str> {
    fs::create_dir_all(dir)?;
    let length = || fs::metadata(dir.join(LOG_FILE)).map_or(0, |m| m.len());
    let mut opened = Sink {
        dir: dir.to_owned(),
        file: None,
        written: length(),
        rotate_at: MAX_BYTES,
    };
    opened.rotate();
    // Nothing is written yet: what is there is the previous launch's.
    let previous = if length() == 0 {
        OLD_LOG_FILE
    } else {
        LOG_FILE
    };
    let unavailable = opened.file.is_none();
    if let Ok(mut sink) = SINK.lock() {
        *sink = Some(opened);
    }
    if unavailable {
        tracing::warn!("log on disk unavailable for now: {LOG_FILE} cannot be opened");
    }
    Ok(previous)
}

/// `seaglass.log` becomes `seaglass.old.log` (replaced), then an empty log is opened.
fn rotate(dir: &Path) -> io::Result<File> {
    let current = dir.join(LOG_FILE);
    if current.exists() {
        fs::rename(&current, dir.join(OLD_LOG_FILE))?;
    }
    OpenOptions::new().create(true).append(true).open(current)
}

/// Destination of the `tracing` lines; a write error is never reported.
pub struct FileWriter;

impl Write for FileWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if WRITING.with(|w| w.replace(true)) {
            return Ok(buf.len());
        }
        let _guard = WritingGuard;
        write_line(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Writes what it receives through `redact` (standard output): a log copied from the terminal
/// ends up in the same reports as the file.
pub struct Redacted<W: Write>(pub W);

impl<W: Write> Write for Redacted<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .write_all(redact(&String::from_utf8_lossy(buf)).as_bytes())?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// `tracing` writes each event in a single call: the whole line goes through `redact`.
fn write_line(buf: &[u8]) {
    let Ok(mut guard) = SINK.lock() else {
        return;
    };
    let Some(sink) = guard.as_mut() else {
        return;
    };
    sink.write(&redact(&String::from_utf8_lossy(buf)));
}

impl<'a> MakeWriter<'a> for FileWriter {
    type Writer = FileWriter;

    fn make_writer(&'a self) -> Self::Writer {
        FileWriter
    }
}

/// Masks URL credentials, query parameters, and fragments (`https://h/p?token=…` →
/// `https://h/p?…`): stream URLs are signed, API/WebSocket URLs carry tokens or codes, and
/// a `seaglass://link?host=…&code=…` link carries the PC's owner code (#270). Also masks the
/// tunnel's identifier (`/d/<id>`) and the user name in a path to a personal folder.
pub fn redact(text: &str) -> String {
    mask_homes(&mask_tunnels(&redact_urls(text)))
}

/// `/d/<32 to 64 hexadecimal characters>` → `/d/…`.
fn mask_tunnels(text: &str) -> String {
    let mut parts = text.split("/d/");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str("/d/");
        let id = part.bytes().take_while(u8::is_ascii_hexdigit).count();
        if (32..=64).contains(&id) {
            out.push('…');
            out.push_str(&part[id..]);
        } else {
            out.push_str(part);
        }
    }
    out
}

/// `C:\Users\<name>\…` (`\\` in a debug format, or `/`), `/home/<name>/…` and `/Users/<name>/…`
/// → `…` in place of the name. Only at the start of a path: `/v2/home/…` is an API address.
fn mask_homes(text: &str) -> String {
    let separator = |c: char| matches!(c, '/' | '\\');
    // ASCII lowercase: same byte positions as `text`.
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (at, folder) in lower
        .match_indices("users")
        .chain(lower.match_indices("home"))
        .collect::<std::collections::BTreeMap<_, _>>()
    {
        let after = at + folder.len();
        let before = lower[..at].trim_end_matches(separator);
        let rooted = before.len() < at;
        // One letter: `error:/home/…` is no drive.
        let drive = before
            .strip_suffix(':')
            .and_then(|b| b.strip_suffix(|c: char| c.is_ascii_alphabetic()))
            .is_some_and(|b| after_color(b) || !b.ends_with(char::is_alphanumeric));
        let start = before.is_empty()
            || after_color(before)
            || before.ends_with(|c: char| {
                c.is_whitespace() || matches!(c, '"' | '\'' | '(' | '=' | ':')
            });
        let name =
            after + (text[after..].len() - text[after..].trim_start_matches(separator).len());
        // A Windows name may hold spaces: up to the next separator, or what a name cannot hold.
        let end = |c: char| {
            separator(c)
                || c.is_control()
                || matches!(
                    c,
                    '"' | '\'' | '<' | '>' | '|' | ':' | '*' | '?' | ',' | ';'
                )
                || (!drive && (c.is_whitespace() || c == ')'))
        };
        if at < done || !rooted || !(drive || start) || name == after {
            continue;
        }
        let mut stop = text[name..].find(end).map_or(text.len(), |n| name + n);
        // No separator after it: the path ends with the name, what is in parentheses is not in it.
        if !text[stop..].starts_with(separator) {
            let path = &text[name..stop];
            stop = name + path.find(" (").or(path.find(')')).unwrap_or(path.len());
        }
        if stop > name {
            out.push_str(&text[done..name]);
            out.push('…');
            done = stop;
        }
    }
    out.push_str(&text[done..]);
    out
}

/// Ends with a color code (`\x1b[0m`), which the standard output has before each value.
fn after_color(text: &str) -> bool {
    text.strip_suffix('m').is_some_and(|t| {
        t.trim_end_matches(|c: char| c.is_ascii_digit() || c == ';')
            .ends_with("\x1b[")
    })
}

fn redact_urls(text: &str) -> String {
    // Most lines hold no URL: skip the lowercase copies below.
    if !text.contains("://") {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((start, scheme_len)) = find_url(rest) {
        let (before, url) = rest.split_at(start);
        out.push_str(before);
        let end = url
            .find(|c: char| {
                c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | ')' | '>' | ']')
            })
            .unwrap_or(url.len());
        let (url, after) = url.split_at(end);
        let (scheme, remainder) = url.split_at(scheme_len);
        out.push_str(scheme);
        // Strip `user:pass@` from the authority part (before `/`, `?`, or `#`).
        let auth_end = remainder.find(['/', '?', '#']).unwrap_or(remainder.len());
        let (authority, tail) = remainder.split_at(auth_end);
        if let Some(at) = authority.rfind('@') {
            out.push_str("…@");
            out.push_str(&authority[at + 1..]);
        } else {
            out.push_str(authority);
        }
        match tail.find(['?', '#']) {
            Some(sep) => {
                out.push_str(&tail[..=sep]);
                out.push('…');
            }
            None => out.push_str(tail),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

fn find_url(text: &str) -> Option<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    ["https://", "http://", "wss://", "ws://", "seaglass://"]
        .into_iter()
        .filter_map(|scheme| lower.find(scheme).map(|pos| (pos, scheme.len())))
        .min_by_key(|(pos, _)| *pos)
}

/// The last `max` lines of a log, if it exists.
pub fn tail(path: &Path, max: usize) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(max);
    Some(lines[from..].join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_hides_query_strings() {
        assert_eq!(
            redact("échec sur https://sp.example/a.flac?token=abc&exp=1 (403)"),
            "échec sur https://sp.example/a.flac?… (403)"
        );
        assert_eq!(
            redact("\"http://x/y?a=1\" et https://z/w"),
            "\"http://x/y?…\" et https://z/w"
        );
        assert_eq!(
            redact("wss://push.tidal.com/ws?token=secret ws://127.0.0.1/#AB23CD"),
            "wss://push.tidal.com/ws?… ws://127.0.0.1/#…"
        );
        assert_eq!(
            redact("HTTPS://user:pass@host.example/path?a=1#frag"),
            "HTTPS://…@host.example/path?…"
        );
        assert_eq!(
            redact("link seaglass://link?host=192.168.1.20:47801&code=H4KX9QMT2WZP refused"),
            "link seaglass://link?… refused"
        );
        assert_eq!(redact("rien à masquer"), "rien à masquer");
    }

    #[test]
    fn redact_hides_the_tunnel_identifier() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            redact(&format!("relay https://jam.example/sub/d/{id} (404)")),
            "relay https://jam.example/sub/d/… (404)"
        );
        assert_eq!(redact(&format!("POST /d/{id}: busy")), "POST /d/…: busy");
        assert_eq!(redact("/d/abc /d/ x/d/12"), "/d/abc /d/ x/d/12");
    }

    #[test]
    fn redact_hides_the_user_name() {
        for (text, masked) in [
            (
                r"open C:\Users\Jean Dupont\AppData\x.db failed",
                r"open C:\Users\…\AppData\x.db failed",
            ),
            (
                r#""C:\\Users\\jean\\mpv.exe""#,
                r#""C:\\Users\\…\\mpv.exe""#,
            ),
            (
                "c:/users/jean/a D:/Users/léa/b",
                "c:/users/…/a D:/Users/…/b",
            ),
            (r"home is C:\Users\jean", r"home is C:\Users\…"),
            ("/home/jean/.config (denied)", "/home/…/.config (denied)"),
            ("path=/home/jean, retry", "path=/home/…, retry"),
            // Without a separator after the name, the rest of the line stays.
            (r"open C:\Users\jean (denied)", r"open C:\Users\… (denied)"),
            (
                r"(in C:\Users\Jean Dupont) failed",
                r"(in C:\Users\…) failed",
            ),
            (r"path=C:\Users\jean, retry", r"path=C:\Users\…, retry"),
            (
                r"C:\Users\Jean (Pro)\x.db failed",
                r"C:\Users\…\x.db failed",
            ),
            (
                "error:/home/jean is read-only",
                "error:/home/… is read-only",
            ),
            ("\"/Users/jean/Library\"", "\"/Users/…/Library\""),
            ("file:///home/jean/x", "file:///home/…/x"),
        ] {
            assert_eq!(redact(text), masked);
        }
        for kept in [
            "https://api.example/v2/home/feed/static",
            "GET /v2/home/pages/x",
            "home page loaded / users online",
            "3 users / 2 homes",
            "/home/",
        ] {
            assert_eq!(redact(kept), kept);
        }
    }

    #[test]
    fn redact_knows_color_codes() {
        for (text, masked) in [
            (
                "\x1b[2murl\x1b[0m\x1b[2m=\x1b[0mhttps://cdn/x?sig=1\x1b[0m done",
                "\x1b[2murl\x1b[0m\x1b[2m=\x1b[0mhttps://cdn/x?…\x1b[0m done",
            ),
            (
                "\x1b[1;31m/home/jean\x1b[0m denied",
                "\x1b[1;31m/home/…\x1b[0m denied",
            ),
            (
                "\x1b[0mC:\\Users\\Jean Dupont\\x.db",
                "\x1b[0mC:\\Users\\…\\x.db",
            ),
            (
                "\x1b[0mC:\\Users\\Jean Dupont\x1b[0m denied",
                "\x1b[0mC:\\Users\\…\x1b[0m denied",
            ),
        ] {
            assert_eq!(redact(text), masked);
        }
    }

    #[test]
    fn standard_output_is_redacted_too() {
        let mut out = Redacted(Vec::new());
        out.write_all(b"GET https://cdn/x.flac?sig=secret\n")
            .unwrap();
        assert_eq!(
            String::from_utf8(out.0).unwrap(),
            "GET https://cdn/x.flac?…\n"
        );
    }

    /// Only test that touches the global log `SINK`.
    #[test]
    fn writer_redacts_and_rotates_at_open() {
        let dir = std::env::temp_dir().join(format!("seaglass-log-{}", std::process::id()));
        open(&dir).unwrap();
        FileWriter
            .write_all(b"lecture de https://cdn/x.flac?sig=secret\n")
            .unwrap();
        let first = fs::read_to_string(dir.join(LOG_FILE)).unwrap();
        assert_eq!(first, "lecture de https://cdn/x.flac?…\n");
        assert_eq!(open(&dir).unwrap(), OLD_LOG_FILE);
        assert_eq!(fs::read_to_string(dir.join(OLD_LOG_FILE)).unwrap(), first);
        assert_eq!(fs::read_to_string(dir.join(LOG_FILE)).unwrap(), "");
        // The old log is held (a folder with something in it cannot be replaced): the launch still
        // has a log, after the previous one's (#457).
        FileWriter.write_all(b"before\n").unwrap();
        fs::remove_file(dir.join(OLD_LOG_FILE)).unwrap();
        fs::create_dir_all(dir.join(OLD_LOG_FILE).join("x")).unwrap();
        assert_eq!(open(&dir).unwrap(), LOG_FILE);
        FileWriter.write_all(b"after\n").unwrap();
        let log = fs::read_to_string(dir.join(LOG_FILE)).unwrap();
        assert_eq!(log, "before\nafter\n");
        if let Ok(mut sink) = SINK.lock() {
            *sink = None;
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    /// #350: no line is lost, and the rotation is not tried again at each of them.
    #[test]
    fn a_log_that_cannot_rotate_goes_on() {
        let dir = std::env::temp_dir().join(format!("seaglass-rotate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // A folder with something in it cannot be replaced by the log.
        let blocked = dir.join(OLD_LOG_FILE);
        fs::create_dir_all(blocked.join("x")).unwrap();
        let mut sink = Sink {
            dir: dir.clone(),
            file: Some(rotate(&dir).unwrap()),
            written: MAX_BYTES,
            rotate_at: MAX_BYTES,
        };
        sink.write("one\n");
        assert_eq!(sink.rotate_at, MAX_BYTES + RETRY_BYTES);
        sink.write("two\n");
        let current = dir.join(LOG_FILE);
        assert_eq!(fs::read_to_string(&current).unwrap(), "one\ntwo\n");

        // Possible again: at the next try only.
        fs::remove_dir_all(&blocked).unwrap();
        sink.write("three\n");
        assert!(!blocked.exists());
        sink.written = sink.rotate_at;
        sink.write("four\n");
        assert_eq!(fs::read_to_string(&blocked).unwrap(), "one\ntwo\nthree\n");
        assert_eq!(fs::read_to_string(&current).unwrap(), "four\n");
        assert_eq!((sink.written, sink.rotate_at), (5, MAX_BYTES));
        drop(sink);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tail_keeps_last_lines() {
        let dir = std::env::temp_dir().join(format!("seaglass-tail-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.log");
        fs::write(&path, "a\nb\nc\nd\n").unwrap();
        assert_eq!(tail(&path, 2).as_deref(), Some("c\nd"));
        assert_eq!(tail(&path, 10).as_deref(), Some("a\nb\nc\nd"));
        assert_eq!(tail(&dir.join("absent.log"), 2), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
