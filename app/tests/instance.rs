//! E2E on the real executable: single instance, forwarded commands, clean exit, first-run
//! settings, and start-up with its shortcut already taken. Each test runs its own isolated
//! instance (`SNAPIX_INSTANCE`, `SNAPIX_DATA_DIR`), next to a Snapix the user may be running.

use snapix_core::settings::Settings;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_snapix");

struct Instance {
    suffix: String,
    dir: PathBuf,
}

impl Instance {
    fn new(name: &str) -> Instance {
        let suffix = format!("-e2e-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(format!("snapix{suffix}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Instance { suffix, dir }
    }

    fn cmd(&self) -> Command {
        let mut c = Command::new(EXE);
        c.env("SNAPIX_INSTANCE", &self.suffix).env("SNAPIX_DATA_DIR", &self.dir);
        c
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("snapix.log")).unwrap_or_default()
    }

    fn wait_log(&self, needle: &str) {
        let start = Instant::now();
        while !self.log().contains(needle) {
            assert!(
                start.elapsed() < Duration::from_secs(15),
                "no {needle:?} in the log:\n{}",
                self.log()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // never leave an instance behind, even when an assertion failed
        let _ = self.cmd().arg("--quit").status();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn wait_exit(child: &mut Child, timeout: Duration) -> ExitStatus {
    let start = Instant::now();
    loop {
        if let Some(s) = child.try_wait().unwrap() {
            return s;
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            panic!("the instance did not exit within {timeout:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn write_settings(dir: &Path, hotkey: &str) {
    std::fs::write(
        dir.join("settings.toml"),
        format!("language = \"en\"\n[hotkeys]\ncapture = \"{hotkey}\"\n"),
    )
    .unwrap();
}

#[test]
fn second_instance_forwards_and_quit_ends_the_first() {
    let i = Instance::new("fwd");
    write_settings(&i.dir, "Ctrl+Alt+Shift+F22");
    let mut first = i.cmd().spawn().unwrap();
    i.wait_log("ready");
    assert!(
        i.log().contains("shortcut Ctrl+Alt+Shift+F22 registered"),
        "{}",
        i.log()
    );

    let t = Instant::now();
    let st = i.cmd().arg("--capture").status().unwrap();
    assert!(st.success(), "forwarding instance exit: {st:?}");
    assert!(
        t.elapsed() < Duration::from_secs(5),
        "forwarding took {:?}",
        t.elapsed()
    );
    i.wait_log("command: capture (second instance)");

    // a second start without a command (double click) makes the running one show itself
    assert!(i.cmd().status().unwrap().success());
    i.wait_log("command: activate (second instance)");
    i.wait_log("notification: Snapix is in the notification area");
    // a bad argument is refused, not forwarded
    assert_eq!(i.cmd().arg("--nope").status().unwrap().code(), Some(2));
    // so is one that isn't valid Unicode (a lone surrogate), without a panic
    use std::os::windows::ffi::OsStringExt;
    let bad = std::ffi::OsString::from_wide(&[0x2D, 0x2D, 0xD800]);
    assert_eq!(i.cmd().arg(bad).status().unwrap().code(), Some(2));

    assert!(i.cmd().arg("--quit").status().unwrap().success());
    let st = wait_exit(&mut first, Duration::from_secs(10));
    assert_eq!(st.code(), Some(0), "{}", i.log());
    assert!(i.log().contains("exit"));
}

#[test]
fn quit_without_a_running_instance_does_not_start_one() {
    let i = Instance::new("quit");
    let t = Instant::now();
    assert!(i.cmd().arg("--quit").status().unwrap().success());
    assert!(t.elapsed() < Duration::from_secs(5));
    assert!(
        i.log().contains("no running instance") && !i.log().contains("ready"),
        "{}",
        i.log()
    );
}

#[test]
fn a_command_on_the_first_start_is_executed() {
    let i = Instance::new("firstcmd");
    write_settings(&i.dir, "Ctrl+Alt+Shift+F20");
    let mut first = i.cmd().arg("--capture").spawn().unwrap();
    i.wait_log("command: capture (command line)");
    assert!(i.cmd().arg("--quit").status().unwrap().success());
    assert_eq!(wait_exit(&mut first, Duration::from_secs(10)).code(), Some(0));
}

#[test]
fn repeat_without_a_region_opens_the_overlay() {
    let i = Instance::new("repeat");
    write_settings(&i.dir, "Ctrl+Alt+Shift+F16");
    let mut first = i.cmd().spawn().unwrap();
    i.wait_log("GPU ");
    assert!(i.cmd().arg("--repeat").status().unwrap().success());
    i.wait_log("command: repeat (second instance)");
    i.wait_log("repeat: no region yet, one is chosen");
    assert!(i.cmd().arg("--quit").status().unwrap().success());
    assert_eq!(wait_exit(&mut first, Duration::from_secs(10)).code(), Some(0));
}

/// Debug builds: the device is destroyed on purpose; the app makes a new one and goes on.
#[test]
#[cfg_attr(not(debug_assertions), ignore = "--lose-gpu exists only in debug builds")]
fn a_lost_gpu_is_made_again() {
    let i = Instance::new("gpulost");
    write_settings(&i.dir, "Ctrl+Alt+Shift+F17");
    let mut first = i.cmd().spawn().unwrap();
    i.wait_log("GPU ready");
    assert!(i.cmd().arg("--lose-gpu").status().unwrap().success());
    i.wait_log("GPU lost");
    i.wait_log("GPU recovered");
    assert_eq!(i.log().matches("GPU ready in").count(), 2, "{}", i.log());
    // still serving commands
    assert!(i.cmd().arg("--quit").status().unwrap().success());
    assert_eq!(wait_exit(&mut first, Duration::from_secs(10)).code(), Some(0));
}

#[test]
fn first_run_writes_default_settings_and_initialises_the_gpu() {
    let i = Instance::new("first");
    let mut first = i.cmd().spawn().unwrap();
    i.wait_log("ready");
    let text = std::fs::read_to_string(i.dir.join("settings.toml")).expect("settings written on first run");
    let (s, warnings) = Settings::from_toml(&text);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(s, Settings::default());
    // GPU on its worker: the instance is ready before it, then reports it
    i.wait_log("GPU ");
    assert!(
        i.log().contains("GPU ready") || i.log().contains("GPU unavailable"),
        "{}",
        i.log()
    );
    // the first run asks for the shortcut (with a GPU), or at least says where Snapix is
    if i.log().contains("GPU ready") {
        i.wait_log("welcome shown");
    } else {
        i.wait_log("notification: Snapix is in the notification area");
    }
    assert!(i.cmd().arg("--quit").status().unwrap().success());
    assert_eq!(wait_exit(&mut first, Duration::from_secs(10)).code(), Some(0));
}

#[test]
fn a_taken_shortcut_is_reported_and_the_app_still_runs() {
    use snapix_win::host::Host;
    let i = Instance::new("taken");
    // another "program" (this test) owns the shortcut
    let other = Host::new(&format!("{}-other", i.suffix), |_| {}).unwrap();
    let k = "Ctrl+Alt+Shift+F21".parse().unwrap();
    snapix_win::hotkey::register(other.hwnd(), 1, &k).unwrap();
    write_settings(&i.dir, "Ctrl+Alt+Shift+F21");
    let mut first = i.cmd().spawn().unwrap();
    i.wait_log("ready");
    assert!(
        i.log().contains("The shortcut Ctrl+Alt+Shift+F21 is already used"),
        "{}",
        i.log()
    );
    assert!(i.log().contains("HotkeyInUse"), "typed error in the log: {}", i.log());
    // and told to the user, not only logged (the notification may be logged just after "ready")
    i.wait_log("notification: The shortcut Ctrl+Alt+Shift+F21 is already used");
    // still serving commands
    assert!(i.cmd().arg("--capture").status().unwrap().success());
    i.wait_log("command: capture (second instance)");
    assert!(i.cmd().arg("--quit").status().unwrap().success());
    assert_eq!(wait_exit(&mut first, Duration::from_secs(10)).code(), Some(0));
    snapix_win::hotkey::unregister(other.hwnd(), 1);
}
