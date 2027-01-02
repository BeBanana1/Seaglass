//! macOS's default output device (#547), asked of CoreAudio. Two functions of the system,
//! declared here: a crate for them would be one more to compile.

use std::ffi::c_void;
use std::sync::{LazyLock, Once};

use objc2::rc::Retained;
use objc2_foundation::NSString;
use tokio::sync::watch;

type ObjectId = u32;
type Status = i32;

/// `AudioObjectPropertyAddress`.
#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

type Listener = unsafe extern "C" fn(ObjectId, u32, *const Address, *mut c_void) -> Status;

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyData(
        object: ObjectId,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> Status;
    fn AudioObjectAddPropertyListener(
        object: ObjectId,
        address: *const Address,
        listener: Listener,
        client: *mut c_void,
    ) -> Status;
}

/// `kAudioObjectSystemObject`.
const SYSTEM: ObjectId = 1;
/// `kAudioObjectUnknown`: no output at all.
const UNKNOWN: ObjectId = 0;
/// `kAudioHardwarePropertyDefaultOutputDevice`.
const DEFAULT_OUTPUT: Address = global(*b"dOut");
/// `kAudioDevicePropertyDeviceUID`.
const DEVICE_UID: Address = global(*b"uid ");

/// Global scope (`kAudioObjectPropertyScopeGlobal`), main element.
const fn global(selector: [u8; 4]) -> Address {
    Address {
        selector: u32::from_be_bytes(selector),
        scope: u32::from_be_bytes(*b"glob"),
        element: 0,
    }
}

/// UID of the default output device: what mpv writes after `coreaudio/`
/// (`ca_get_device_list` in its `ao_coreaudio_utils.c`).
pub fn default_output_uid() -> Option<String> {
    let mut device = UNKNOWN;
    let mut size = size_of::<ObjectId>() as u32;
    // SAFETY: the property is an `AudioObjectID`; `size` is the size of `device`, and both
    // outlive the call.
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM,
            &DEFAULT_OUTPUT,
            0,
            std::ptr::null(),
            &mut size,
            (&raw mut device).cast(),
        )
    };
    if status != 0 || device == UNKNOWN {
        return None;
    }
    let mut uid: *mut NSString = std::ptr::null_mut();
    let mut size = size_of::<*mut NSString>() as u32;
    // SAFETY: the property is a `CFStringRef`, the same object as an `NSString` (toll-free
    // bridged); `size` is the size of the pointer, and both outlive the call.
    let status = unsafe {
        AudioObjectGetPropertyData(
            device,
            &DEVICE_UID,
            0,
            std::ptr::null(),
            &mut size,
            (&raw mut uid).cast(),
        )
    };
    if status != 0 {
        return None;
    }
    // SAFETY: null, or a string the caller has to release, as CoreAudio documents it.
    let uid = unsafe { Retained::from_raw(uid) }?;
    Some(uid.to_string()).filter(|uid| !uid.is_empty())
}

static CHANGES: LazyLock<watch::Sender<()>> = LazyLock::new(|| watch::Sender::new(()));

/// Called on a thread of CoreAudio.
unsafe extern "C" fn on_change(
    _object: ObjectId,
    _count: u32,
    _addresses: *const Address,
    _client: *mut c_void,
) -> Status {
    CHANGES.send_replace(());
    0
}

/// Marked as changed each time macOS has another default output. The listener is added once and
/// stays for the life of the app.
pub fn default_output_changes() -> watch::Receiver<()> {
    static LISTEN: Once = Once::new();

    let changes = CHANGES.subscribe();
    LISTEN.call_once(|| {
        // SAFETY: `on_change` uses none of its pointers and is never removed.
        let status = unsafe {
            AudioObjectAddPropertyListener(SYSTEM, &DEFAULT_OUTPUT, on_change, std::ptr::null_mut())
        };
        if status != 0 {
            tracing::warn!("default output device not followed: CoreAudio status {status}");
        }
    });
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The CI's Mac has an output, like any other.
    #[test]
    fn the_default_output_has_a_uid() {
        let uid = default_output_uid().expect("default output device");
        assert!(!uid.chars().any(char::is_control), "{uid:?}");
        assert_eq!(default_output_uid(), Some(uid));
    }

    #[test]
    fn a_change_reaches_every_receiver() {
        let mut a = default_output_changes();
        let b = default_output_changes();
        a.mark_unchanged();
        // SAFETY: the function uses none of its arguments.
        unsafe { on_change(SYSTEM, 0, std::ptr::null(), std::ptr::null_mut()) };
        assert!(a.has_changed().unwrap());
        assert!(b.has_changed().unwrap());
    }
}
