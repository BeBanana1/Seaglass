//! Linux notification (gitea#435): `org.freedesktop.Notifications` on the session bus, like
//! `notify-send`. The `default` action (click on the notification) arrives through the
//! `ActionInvoked` signal; it is awaited until the notification closes, at most 24 h.

use std::collections::HashMap;
use std::time::Duration;

use futures_util::{Stream, StreamExt};
use tauri::AppHandle;
use tokio::sync::Mutex;
use zbus::proxy::SignalStream;
use zbus::zvariant::Value;
use zbus::{Connection, Proxy};

use super::{Notice, escape};
use crate::i18n::tr;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const WAIT: Duration = Duration::from_secs(24 * 3600);
/// A click closes the notification too, and some servers say so before the click itself.
const LATE_CLICK: Duration = Duration::from_millis(500);

static SESSION: Mutex<Option<Connection>> = Mutex::const_new(None);

async fn shared_session() -> zbus::Result<Connection> {
    let mut guard = SESSION.lock().await;
    if let Some(conn) = guard.as_ref() {
        return Ok(conn.clone());
    }
    let conn = Connection::session().await?;
    *guard = Some(conn.clone());
    Ok(conn)
}

/// A notification on screen, with the signals that say what becomes of it.
struct Shown {
    id: u32,
    invoked: SignalStream<'static>,
    closed: SignalStream<'static>,
}

pub async fn show(app: &AppHandle, notice: Notice) -> zbus::Result<()> {
    let shown = match send(&notice).await {
        Ok(shown) => shown,
        // The session bus was restarted, or closed the connection kept since the last notification:
        // nothing before the first call tells it. Once more, on a new one (#459).
        Err(e) => {
            tracing::debug!("notification: new connection to the session bus ({e})");
            *SESSION.lock().await = None;
            send(&notice).await?
        }
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Ok(true) = tokio::time::timeout(WAIT, clicked(shown)).await {
            super::clicked(&app, notice.target);
        }
    });
    Ok(())
}

async fn send(notice: &Notice) -> zbus::Result<Shown> {
    let conn = shared_session().await?;
    let proxy = Proxy::new(&conn, NAME, PATH, NAME).await?;
    // Subscribe before sending: an immediate click is not lost.
    let invoked = proxy.receive_signal("ActionInvoked").await?;
    let closed = proxy.receive_signal("NotificationClosed").await?;
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    let actions = vec!["default", tr("Ouvrir", "Open")];
    let id: u32 = proxy
        .call(
            "Notify",
            &(
                "Seaglass",
                0u32,
                "",
                // The summary is plain text according to the specification; only the body may be
                // read as markup (`body-markup`).
                notice.title.as_str(),
                escape(&notice.body),
                actions,
                hints,
                -1i32,
            ),
        )
        .await?;
    Ok(Shown {
        id,
        invoked,
        closed,
    })
}

/// Waits until the notification is gone; whether it was clicked.
async fn clicked(shown: Shown) -> bool {
    let id = shown.id;
    let invoked = shown.invoked.filter_map(|msg| {
        let action = msg.body().deserialize::<(u32, String)>().ok();
        std::future::ready(action.filter(|(nid, _)| *nid == id).map(|(_, key)| key))
    });
    let closed = shown.closed.filter_map(|msg| {
        let reason = msg.body().deserialize::<(u32, u32)>().ok();
        std::future::ready(reason.filter(|(nid, _)| *nid == id).map(|_| ()))
    });
    let action = first_action(std::pin::pin!(invoked), std::pin::pin!(closed)).await;
    action.as_deref() == Some("default")
}

/// Action chosen on the notification, `None` if it closed without one. The two signals come in any
/// order, each through its own stream: a click read just after the closing still counts (#459).
async fn first_action(
    mut invoked: impl Stream<Item = String> + Unpin,
    mut closed: impl Stream<Item = ()> + Unpin,
) -> Option<String> {
    tokio::select! {
        // Both already there: the click first, instead of one of the two at random (#429).
        biased;
        action = invoked.next() => action,
        _ = closed.next() => tokio::time::timeout(LATE_CLICK, invoked.next())
            .await
            .ok()
            .flatten(),
    }
}

#[cfg(test)]
mod tests {
    use futures_util::stream;

    use super::*;

    fn after(delay: Duration) -> impl Stream<Item = ()> + Unpin {
        Box::pin(stream::once(tokio::time::sleep(delay)))
    }

    fn click_after(delay: Duration) -> impl Stream<Item = String> + Unpin {
        after(delay).map(|()| "default".to_owned())
    }

    #[tokio::test]
    async fn a_click_counts_on_either_side_of_the_closing() {
        let ms = Duration::from_millis;
        for (click, closing) in [(0, 0), (1, 30), (60, 30)] {
            let action = first_action(click_after(ms(click)), after(ms(closing))).await;
            assert_eq!(action.as_deref(), Some("default"), "{click} ms");
        }
    }

    #[tokio::test]
    async fn closed_without_a_click() {
        let closed = after(Duration::from_millis(1));
        assert_eq!(first_action(stream::pending(), closed).await, None);
    }
}
