//! macOS notification (#371): UserNotifications framework. The page to open is in the notification's
//! identifier: a click still finds it after the app was closed, and the same release is not shown
//! twice.
//!
//! macOS asks the user on the first request, then remembers the answer (System Settings ›
//! Notifications). It only knows apps in a bundle: outside `Seaglass.app` (`tauri dev`, tests),
//! asking for the center stops the process, hence `available`.

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{NSError, NSObject, NSObjectProtocol, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationDefaultActionIdentifier, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};
use tauri::AppHandle;

use super::Notice;
use crate::commands::link::LinkTarget;

define_class!(
    // SAFETY: `NSObject` sets no condition on its subclasses, and this one has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = AppHandle]
    struct Delegate;

    // SAFETY: nothing to guarantee.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the signatures are the protocol's.
    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        /// Without it, nothing shows while the app is in front.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((
                UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,
            ));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            // SAFETY: constant of the framework.
            let click = unsafe { UNNotificationDefaultActionIdentifier };
            if *response.actionIdentifier() == *click {
                let id = response.notification().request().identifier().to_string();
                match target(&id) {
                    Some(target) => super::clicked(self.ivars(), target),
                    None => tracing::warn!("notification without a page"),
                }
            }
            done.call(());
        }
    }
);

impl Delegate {
    fn new(app: AppHandle) -> Retained<Self> {
        let this = Self::alloc().set_ivars(app);
        // SAFETY: `NSObject`'s `init`.
        unsafe { msg_send![super(this), init] }
    }
}

/// In `Seaglass.app/Contents/MacOS/`?
fn available() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.ancestors()
                .nth(3)
                .map(|app| app.extension() == Some("app".as_ref()))
        })
        .unwrap_or(false)
}

/// Never empty: macOS stops the process on an empty identifier.
fn identifier(target: &LinkTarget) -> Option<String> {
    serde_json::to_string(target).ok()
}

fn target(identifier: &str) -> Option<LinkTarget> {
    serde_json::from_str(identifier).ok()
}

/// Receives the clicks. From `setup`: macOS hands over the click that started the app right after.
pub fn listen(app: &AppHandle) {
    if !available() {
        tracing::info!("notifications: not in an app bundle, none will show");
        return;
    }
    let delegate = Delegate::new(app.clone());
    UNUserNotificationCenter::currentNotificationCenter()
        .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // The center does not keep its delegate alive: this one lasts as long as the app.
    let _ = Retained::into_raw(delegate);
}

/// Asks the user the first time; afterwards macOS answers for them. `then` runs once allowed.
pub fn authorize(then: impl Fn() + Send + 'static) {
    if !available() {
        return;
    }
    let answer = RcBlock::new(move |allowed: Bool, error: *mut NSError| {
        if allowed.as_bool() {
            then();
        } else {
            tracing::warn!("notifications refused by macOS: {}", describe(error));
        }
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &answer);
}

pub fn show(notice: Notice) {
    let Some(id) = identifier(&notice.target) else {
        tracing::warn!("notification not shown: its page has no identifier");
        return;
    };
    authorize(move || {
        // No sound: it would play over the music.
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&notice.title));
        content.setBody(&NSString::from_str(&notice.body));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(&id),
            &content,
            None,
        );
        let sent = RcBlock::new(|error: *mut NSError| {
            if !error.is_null() {
                tracing::warn!("notification not shown: {}", describe(error));
            }
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, Some(&sent));
    });
}

fn describe(error: *mut NSError) -> String {
    // SAFETY: null, or an error macOS keeps alive during the handler.
    unsafe { error.as_ref() }.map_or_else(
        || "no reason given".to_owned(),
        |e| e.localizedDescription().to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_survives_in_the_identifier() {
        for page in [
            LinkTarget::Feed,
            LinkTarget::Album {
                id: 12,
                track: None,
            },
        ] {
            assert_eq!(target(&identifier(&page).unwrap()), Some(page));
        }
        assert_eq!(target("something else"), None);
    }

    /// Asking for the center here would stop the tests.
    #[test]
    fn nothing_is_asked_outside_a_bundle() {
        assert!(!available());
        authorize(|| unreachable!());
    }
}
