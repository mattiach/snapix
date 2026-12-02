//! Host window, global shortcuts and single instance, against the real Windows APIs.
//! Shortcuts use Ctrl+Alt+Shift+F23/F24, which no keyboard sends by accident.

use snapix_core::hotkey::Hotkey;
use snapix_win::host::{Host, HostEvent, pump};
use snapix_win::{Kind, hotkey, instance};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, PostMessageW, WM_CLOSE, WM_HOTKEY};

fn recording_host(suffix: &str) -> (Host, Rc<RefCell<Vec<HostEvent>>>) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    let host = Host::new(suffix, move |e| sink.borrow_mut().push(e)).expect("host window");
    (host, events)
}

#[test]
fn hotkey_registration_conflict_and_delivery() {
    let (a, events) = recording_host("-test-hk-a");
    let (b, _) = recording_host("-test-hk-b");
    let k: Hotkey = "Ctrl+Alt+Shift+F24".parse().unwrap();
    hotkey::register(a.hwnd(), 7, &k).expect("first registration");
    let e = hotkey::register(b.hwnd(), 7, &k).expect_err("same shortcut twice");
    assert_eq!(e.kind, Kind::HotkeyInUse, "{e}");
    assert_eq!(e.message_id(), "error-hotkey-in-use");
    // what Windows posts when the shortcut is pressed
    // SAFETY: a message to the host window, alive for the test.
    unsafe { PostMessageW(Some(a.hwnd()), WM_HOTKEY, WPARAM(7), LPARAM(0)).unwrap() };
    pump();
    assert_eq!(events.borrow().as_slice(), &[HostEvent::Hotkey(7)]);
    hotkey::unregister(a.hwnd(), 7);
    hotkey::register(b.hwnd(), 7, &k).expect("free again after unregister");
    hotkey::unregister(b.hwnd(), 7);
}

#[test]
fn single_instance_and_forwarding() {
    let suffix = format!("-test-inst-{}", std::process::id());
    let guard = instance::acquire(&suffix).unwrap().expect("first is primary");
    assert!(instance::acquire(&suffix).unwrap().is_none(), "second sees the first");
    let (_host, events) = recording_host(&suffix);
    instance::forward(&suffix, "capture", Duration::from_secs(2)).expect("forwarded");
    assert_eq!(events.borrow().as_slice(), &[HostEvent::Command("capture".into())]);
    drop(guard);
    assert!(
        instance::acquire(&suffix).unwrap().is_some(),
        "free after the primary ends"
    );
}

#[test]
fn forwarding_without_a_running_instance_times_out_with_a_typed_error() {
    let e = instance::forward("-test-nobody-here", "capture", Duration::from_millis(200)).unwrap_err();
    assert_eq!(e.kind, Kind::TargetUnavailable);
}

#[test]
fn a_close_from_windows_asks_to_quit_and_keeps_the_window() {
    // the Restart Manager of an installer closes running apps with WM_CLOSE
    let suffix = format!("-test-close-{}", std::process::id());
    let (host, events) = recording_host(&suffix);
    // SAFETY: a message to the host window, alive for the test.
    unsafe { PostMessageW(Some(host.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
    pump();
    assert_eq!(events.borrow().as_slice(), &[HostEvent::Quit]);
    // SAFETY: a query on a window handle.
    assert!(
        unsafe { IsWindow(Some(host.hwnd())) }.as_bool(),
        "still reachable until the app ends"
    );
    instance::forward(&suffix, "quit", Duration::from_secs(2)).expect("a second start still reaches it");
}
