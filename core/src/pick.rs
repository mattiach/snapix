//! What the capture overlay selects, from pointer input in virtual-desktop pixels. Pure logic:
//! the overlay windows feed it and draw `highlight()`.
//!
//! - Region: drag a rectangle; a click without a drag takes the window under the pointer.
//! - Window: click the window under the pointer.
//! - Screen: click a monitor.

use crate::desktop::{Desktop, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Region,
    Window,
    Screen,
}

/// A top-level window at capture time (frame bounds from DWM, without the shadow).
#[derive(Clone, Debug, PartialEq)]
pub struct WindowInfo {
    pub rect: Rect,
    pub hwnd: isize,
    /// Explicit window shape in desktop coordinates, when Windows supplies one.
    pub hit_regions: Option<Vec<Rect>>,
}

impl WindowInfo {
    fn contains(&self, x: i32, y: i32) -> bool {
        self.rect.contains(x, y)
            && self
                .hit_regions
                .as_ref()
                .is_none_or(|regions| regions.iter().any(|r| r.contains(x, y)))
    }
}

/// A drag shorter than this (in both directions) is a click.
pub const CLICK_SLOP: u32 = 3;

#[derive(Clone, Debug, Default)]
pub struct Picker {
    pub mode: Mode,
    pub cursor: (i32, i32),
    drag_from: Option<(i32, i32)>,
}

impl Picker {
    pub fn new(mode: Mode, cursor: (i32, i32)) -> Picker {
        Picker {
            mode,
            cursor,
            drag_from: None,
        }
    }

    /// A region is being drawn (only in Region mode).
    pub fn dragging(&self) -> bool {
        self.mode == Mode::Region && self.drag_from.is_some_and(|a| !is_click(a, self.cursor))
    }

    pub fn press(&mut self, p: (i32, i32)) {
        self.cursor = p;
        self.drag_from = Some(p);
    }

    pub fn moved(&mut self, p: (i32, i32)) {
        self.cursor = p;
    }

    /// Button released: the selection, if any (None = nothing under the pointer).
    pub fn release(&mut self, p: (i32, i32), desktop: &Desktop, windows: &[WindowInfo]) -> Option<Rect> {
        self.cursor = p;
        let dragging = self.dragging();
        let from = self.drag_from.take()?;
        if dragging {
            return desktop.clip(&Rect::spanning(from, p));
        }
        self.target(desktop, windows)
    }

    /// The rectangle to show: the drag, or what a click would take.
    pub fn highlight(&self, desktop: &Desktop, windows: &[WindowInfo]) -> Option<Rect> {
        match self.drag_from {
            Some(from) if self.dragging() => desktop.clip(&Rect::spanning(from, self.cursor)),
            _ => self.target(desktop, windows),
        }
    }

    fn target(&self, desktop: &Desktop, windows: &[WindowInfo]) -> Option<Rect> {
        let (x, y) = self.cursor;
        match self.mode {
            Mode::Region | Mode::Window => windows
                .iter()
                .find(|w| w.contains(x, y))
                .and_then(|w| desktop.clip(&w.rect)),
            Mode::Screen => desktop.monitor_near(x, y).map(|i| desktop.monitors[i].rect),
        }
    }
}

fn is_click(a: (i32, i32), b: (i32, i32)) -> bool {
    a.0.abs_diff(b.0) < CLICK_SLOP && a.1.abs_diff(b.1) < CLICK_SLOP
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::tests::layouts;

    fn wins() -> Vec<WindowInfo> {
        vec![
            // topmost first: a small dialog over a big window, a window hanging off the left edge
            WindowInfo {
                rect: Rect::new(100, 100, 300, 200),
                hwnd: 1,
                hit_regions: None,
            },
            WindowInfo {
                rect: Rect::new(0, 0, 1200, 900),
                hwnd: 2,
                hit_regions: None,
            },
            WindowInfo {
                rect: Rect::new(-500, 1000, 800, 300),
                hwnd: 3,
                hit_regions: None,
            },
        ]
    }

    #[test]
    fn region_drag_in_any_direction_and_across_monitors() {
        let (_, d) = &layouts()[1]; // left monitor at x -1920
        let mut p = Picker::new(Mode::Region, (0, 0));
        p.press((200, 500));
        p.moved((-300, 400));
        assert!(p.dragging());
        assert_eq!(p.highlight(d, &[]), Some(Rect::new(-300, 400, 501, 101)));
        assert_eq!(p.release((-300, 400), d, &[]), Some(Rect::new(-300, 400, 501, 101)));
        assert!(!p.dragging());
        // dragged past the desktop's edge: clipped
        p.press((10, 10));
        assert_eq!(
            p.release((99_999, -99_999), d, &[]),
            Some(Rect::from_ltrb(10, 0, 2560, 11))
        );
    }

    #[test]
    fn a_click_takes_the_topmost_window_under_the_pointer() {
        let (_, d) = &layouts()[0];
        let mut p = Picker::new(Mode::Region, (0, 0));
        p.moved((150, 150));
        assert_eq!(
            p.highlight(d, &wins()),
            Some(Rect::new(100, 100, 300, 200)),
            "hover shows the window"
        );
        p.press((150, 150));
        assert!(!p.dragging());
        assert_eq!(
            p.release((151, 152), d, &wins()),
            Some(Rect::new(100, 100, 300, 200)),
            "a 1-2 px slip is still a click"
        );
        p.press((800, 800));
        assert_eq!(p.release((800, 800), d, &wins()), Some(Rect::new(0, 0, 1200, 900)));
        p.press((2000, 1200));
        assert_eq!(p.release((2000, 1200), d, &wins()), None, "nothing under the pointer");
    }

    #[test]
    fn shaped_windows_allow_selection_through_their_gaps() {
        let (_, d) = &layouts()[0];
        let mut windows = wins();
        windows[0].hit_regions = Some(vec![Rect::new(100, 100, 50, 200), Rect::new(300, 100, 100, 200)]);
        let mut picker = Picker::new(Mode::Window, (125, 150));
        assert_eq!(picker.highlight(d, &windows), Some(windows[0].rect));
        picker.moved((200, 150));
        assert_eq!(picker.highlight(d, &windows), Some(windows[1].rect));
        picker.press((200, 150));
        assert_eq!(picker.release((200, 150), d, &windows), Some(windows[1].rect));
    }

    #[test]
    fn window_mode_clips_to_the_desktop_and_never_drags() {
        let (_, d) = &layouts()[0];
        let mut p = Picker::new(Mode::Window, (0, 0));
        p.press((10, 1100));
        p.moved((600, 1300));
        assert!(!p.dragging(), "no rectangle in window mode");
        assert_eq!(
            p.release((10, 1100), d, &wins()),
            Some(Rect::new(0, 1000, 300, 300)),
            "off-screen part removed"
        );
    }

    #[test]
    fn screen_mode_takes_the_monitor() {
        let (_, d) = &layouts()[4]; // three monitors, one at x -1920
        let mut p = Picker::new(Mode::Screen, (0, 0));
        p.press((-5, 5));
        assert_eq!(p.release((-5, 5), d, &[]), Some(Rect::new(-1920, 0, 1920, 1080)));
        p.press((3000, 2000));
        assert_eq!(p.release((3000, 2000), d, &[]), Some(Rect::new(2560, 0, 3840, 2160)));
        // in the gap below the left monitor: the nearest one
        p.press((-1000, 1100));
        assert_eq!(p.release((-1000, 1100), d, &[]), Some(Rect::new(-1920, 0, 1920, 1080)));
        p.press((-100, 1300));
        assert_eq!(
            p.release((-100, 1300), d, &[]),
            Some(Rect::new(0, 0, 2560, 1440)),
            "100 px from the primary"
        );
    }

    #[test]
    fn release_without_press_selects_nothing() {
        let (_, d) = &layouts()[0];
        let mut p = Picker::new(Mode::Region, (0, 0));
        assert_eq!(p.release((5, 5), d, &wins()), None);
    }
}
