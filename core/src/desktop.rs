//! The virtual desktop in **physical pixels** (the process is Per-Monitor DPI Aware v2, so Windows
//! reports every monitor and window rectangle in one physical space; coordinates can be negative
//! for monitors left of or above the primary). Frames are BGRA8, tightly packed.

/// A rectangle of whole pixels: `x..x+w`, `y..y+h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect { x, y, w, h }
    }

    /// From edges `left, top, right, bottom` (right/bottom exclusive, as Win32 `RECT`).
    pub fn from_ltrb(l: i32, t: i32, r: i32, b: i32) -> Rect {
        Rect::new(l, t, (r - l).max(0) as u32, (b - t).max(0) as u32)
    }

    /// The pixels between two pixel positions, both included (a drag from `a` to `b`).
    pub fn spanning(a: (i32, i32), b: (i32, i32)) -> Rect {
        Rect::from_ltrb(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0) + 1, a.1.max(b.1) + 1)
    }

    pub fn right(&self) -> i32 {
        self.x + self.w as i32
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h as i32
    }

    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let r = Rect::from_ltrb(
            self.x.max(o.x),
            self.y.max(o.y),
            self.right().min(o.right()),
            self.bottom().min(o.bottom()),
        );
        (!r.is_empty()).then_some(r)
    }

    pub fn union(&self, o: &Rect) -> Rect {
        Rect::from_ltrb(
            self.x.min(o.x),
            self.y.min(o.y),
            self.right().max(o.right()),
            self.bottom().max(o.bottom()),
        )
    }

    pub fn translated(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
}

/// How a monitor is turned (Display settings → Display orientation).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Rotation {
    #[default]
    R0,
    /// Turned 90° clockwise (portrait).
    R90,
    R180,
    R270,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    /// GDI device name ("\\.\DISPLAY1"): stable for the session, matches DXGI outputs.
    pub name: String,
    /// `HMONITOR` value, to match DXGI outputs (valid while the layout does not change).
    pub handle: isize,
    /// Physical pixels in the virtual desktop.
    pub rect: Rect,
    /// DPI / 96 (1.5 at 150 %).
    pub scale: f32,
    pub rotation: Rotation,
    pub primary: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Desktop {
    pub monitors: Vec<Monitor>,
}

impl Desktop {
    /// The smallest rectangle around every monitor (gaps included).
    pub fn bounds(&self) -> Rect {
        self.monitors
            .iter()
            .map(|m| m.rect)
            .reduce(|a, b| a.union(&b))
            .unwrap_or_default()
    }

    /// The monitor that contains the point.
    pub fn monitor_at(&self, x: i32, y: i32) -> Option<usize> {
        self.monitors.iter().position(|m| m.rect.contains(x, y))
    }

    /// The monitor that contains the point, else the nearest (the cursor can sit in a gap of an
    /// irregular layout only for a moment, but callers need an answer).
    pub fn monitor_near(&self, x: i32, y: i32) -> Option<usize> {
        self.monitor_at(x, y).or_else(|| {
            let dist = |r: &Rect| {
                let dx = (r.x - x).max(0).max(x - (r.right() - 1)) as i64;
                let dy = (r.y - y).max(0).max(y - (r.bottom() - 1)) as i64;
                dx * dx + dy * dy
            };
            (0..self.monitors.len()).min_by_key(|&i| dist(&self.monitors[i].rect))
        })
    }

    /// Same monitors, in the same places, sizes, scales and orientations ("repeat the last region"
    /// is only safe then). `handle` is ignored: an HMONITOR can change while the layout doesn't.
    pub fn same_layout(&self, o: &Desktop) -> bool {
        self.monitors.len() == o.monitors.len()
            && self.monitors.iter().zip(&o.monitors).all(|(a, b)| {
                (&a.name, a.rect, a.scale, a.rotation, a.primary) == (&b.name, b.rect, b.scale, b.rotation, b.primary)
            })
    }

    /// The part of `r` on some monitor (clipped to the bounds; pixels in gaps stay inside, they
    /// are transparent in the composed image).
    pub fn clip(&self, r: &Rect) -> Option<Rect> {
        let r = r.intersect(&self.bounds())?;
        self.monitors
            .iter()
            .any(|m| m.rect.intersect(&r).is_some())
            .then_some(r)
    }
}

/// BGRA8 pixels, rows packed (`w * 4` bytes each).
#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Frame({}x{})", self.w, self.h)
    }
}

impl Frame {
    pub fn new(w: u32, h: u32) -> Frame {
        Frame {
            w,
            h,
            bgra: vec![0; w as usize * h as usize * 4],
        }
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y as usize * self.w as usize + x as usize) * 4;
        self.bgra[i..i + 4].try_into().unwrap()
    }

    /// Turn a frame stored in the panel's native orientation upright, for a monitor turned by
    /// `r` (clockwise). The result is `h × w` for 90/270.
    pub fn upright(&self, r: Rotation) -> Frame {
        let (w, h) = (self.w as usize, self.h as usize);
        let (ow, oh) = match r {
            Rotation::R0 | Rotation::R180 => (w, h),
            Rotation::R90 | Rotation::R270 => (h, w),
        };
        if r == Rotation::R0 {
            return self.clone();
        }
        let mut out = vec![0u8; self.bgra.len()];
        for y in 0..h {
            for x in 0..w {
                // destination of source pixel (x, y) when the content is turned counter-clockwise
                // by the monitor's clockwise rotation
                let (dx, dy) = match r {
                    Rotation::R0 => (x, y),
                    Rotation::R90 => (y, w - 1 - x),
                    Rotation::R180 => (w - 1 - x, h - 1 - y),
                    Rotation::R270 => (h - 1 - y, x),
                };
                let s = (y * w + x) * 4;
                let d = (dy * ow + dx) * 4;
                out[d..d + 4].copy_from_slice(&self.bgra[s..s + 4]);
            }
        }
        Frame {
            w: ow as u32,
            h: oh as u32,
            bgra: out,
        }
    }
}

/// The pixels of `region` (virtual-desktop coordinates) from the monitors' frames (`frames[i]` =
/// `desktop.monitors[i]`, upright, the monitor's size). Pixels on no monitor are transparent;
/// captured pixels are made opaque (GDI and some drivers leave alpha at 0).
pub fn compose(desktop: &Desktop, frames: &[Frame], region: Rect) -> Frame {
    let mut out = Frame::new(region.w, region.h);
    for (m, f) in desktop.monitors.iter().zip(frames) {
        let Some(part) = m.rect.intersect(&region) else {
            continue;
        };
        if (f.w, f.h) != (m.rect.w, m.rect.h) {
            log::warn!("frame {}x{} does not match monitor {} {:?}", f.w, f.h, m.name, m.rect);
            continue;
        }
        let (sx, sy) = ((part.x - m.rect.x) as usize, (part.y - m.rect.y) as usize);
        let (dx, dy) = ((part.x - region.x) as usize, (part.y - region.y) as usize);
        let row = part.w as usize * 4;
        for y in 0..part.h as usize {
            let s = ((sy + y) * f.w as usize + sx) * 4;
            let d = ((dy + y) * out.w as usize + dx) * 4;
            let dst = &mut out.bgra[d..d + row];
            dst.copy_from_slice(&f.bgra[s..s + row]);
            for a in dst.iter_mut().skip(3).step_by(4) {
                *a = 255;
            }
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn mon(name: &str, x: i32, y: i32, w: u32, h: u32, scale: f32) -> Monitor {
        Monitor {
            name: name.into(),
            handle: 0,
            rect: Rect::new(x, y, w, h),
            scale,
            rotation: Rotation::R0,
            primary: x == 0 && y == 0,
        }
    }

    /// One 1440p monitor at 150 %, and simulated multi-monitor layouts.
    pub fn layouts() -> Vec<(&'static str, Desktop)> {
        vec![
            (
                "D1 1440p 150%",
                Desktop {
                    monitors: vec![mon("A", 0, 0, 2560, 1440, 1.5)],
                },
            ),
            (
                "secondary on the left, other resolution",
                Desktop {
                    monitors: vec![mon("A", 0, 0, 2560, 1440, 1.5), mon("B", -1920, 360, 1920, 1080, 1.0)],
                },
            ),
            (
                "secondary above, offset",
                Desktop {
                    monitors: vec![mon("A", 0, 0, 2560, 1440, 1.5), mon("B", 1280, -1080, 1920, 1080, 1.0)],
                },
            ),
            (
                "portrait on the right",
                Desktop {
                    monitors: vec![mon("A", 0, 0, 2560, 1440, 1.5), mon("B", 2560, -200, 1080, 1920, 1.0)],
                },
            ),
            (
                "three, mixed scaling",
                Desktop {
                    monitors: vec![
                        mon("A", 0, 0, 2560, 1440, 1.0),
                        mon("B", -1920, 0, 1920, 1080, 1.25),
                        mon("C", 2560, 0, 3840, 2160, 1.75),
                    ],
                },
            ),
        ]
    }

    #[test]
    fn same_layout_ignores_handles_and_nothing_else() {
        let (_, d) = layouts().remove(1);
        let mut other = d.clone();
        other.monitors[1].handle = 0x1234;
        assert!(d.same_layout(&other), "a new HMONITOR alone is the same layout");
        for change in [
            |m: &mut Monitor| m.rect.x -= 1,
            |m: &mut Monitor| m.rect.w = 2560,
            |m: &mut Monitor| m.scale = 1.25,
            |m: &mut Monitor| m.rotation = Rotation::R90,
            |m: &mut Monitor| m.name = "\\\\.\\DISPLAY9".into(),
        ] {
            let mut o = d.clone();
            change(&mut o.monitors[1]);
            assert!(!d.same_layout(&o), "{:?}", o.monitors[1]);
        }
        let mut fewer = d.clone();
        fewer.monitors.pop();
        assert!(!d.same_layout(&fewer), "a monitor unplugged");
    }

    #[test]
    fn rect_basics() {
        let r = Rect::spanning((10, 20), (5, 2));
        assert_eq!(r, Rect::new(5, 2, 6, 19), "drag up-left, both end pixels included");
        assert_eq!(Rect::spanning((3, 3), (3, 3)), Rect::new(3, 3, 1, 1));
        assert!(r.contains(5, 2) && r.contains(10, 20) && !r.contains(11, 20));
        assert_eq!(
            Rect::new(-10, -10, 20, 20).intersect(&Rect::new(0, 0, 50, 50)),
            Some(Rect::new(0, 0, 10, 10))
        );
        assert_eq!(
            Rect::new(0, 0, 10, 10).intersect(&Rect::new(10, 0, 5, 5)),
            None,
            "touching edges share no pixel"
        );
        assert_eq!(Rect::from_ltrb(5, 5, 1, 1), Rect::new(5, 5, 0, 0));
    }

    #[test]
    fn bounds_and_monitor_lookup_with_negative_coordinates() {
        for (name, d) in layouts() {
            let b = d.bounds();
            for (i, m) in d.monitors.iter().enumerate() {
                assert!(
                    b.intersect(&m.rect) == Some(m.rect),
                    "{name}: bounds contain {}",
                    m.name
                );
                // corners of every monitor map back to it
                for (x, y) in [(m.rect.x, m.rect.y), (m.rect.right() - 1, m.rect.bottom() - 1)] {
                    assert_eq!(d.monitor_at(x, y), Some(i), "{name} {} ({x},{y})", m.name);
                }
                assert_ne!(
                    d.monitor_at(m.rect.right(), m.rect.y),
                    Some(i),
                    "{name}: right edge is exclusive"
                );
            }
        }
        let (_, d) = &layouts()[1];
        assert_eq!(d.bounds(), Rect::from_ltrb(-1920, 0, 2560, 1440));
        assert_eq!(d.monitor_at(-1, 400), Some(1));
        assert_eq!(d.monitor_at(-1, 100), None, "gap above the left monitor");
        assert_eq!(d.monitor_near(-1, 100), Some(0), "nearest: the primary, 1 px away");
        assert_eq!(
            d.monitor_near(-1000, 100),
            Some(1),
            "nearest: the left monitor, 260 px below"
        );
        assert_eq!(d.clip(&Rect::new(-3000, -50, 10000, 10000)), Some(d.bounds()));
        assert_eq!(
            d.clip(&Rect::new(-1920, 300, 100, 100)),
            Some(Rect::new(-1920, 300, 100, 100)),
            "partly in the gap: kept whole (the gap is transparent)"
        );
        assert_eq!(
            d.clip(&Rect::new(-1920, 0, 100, 100)),
            None,
            "only gap: nothing to capture"
        );
        assert_eq!(d.clip(&Rect::new(9000, 0, 10, 10)), None);
    }

    fn solid(w: u32, h: u32, v: u8) -> Frame {
        let mut f = Frame::new(w, h);
        for p in f.bgra.chunks_exact_mut(4) {
            p.copy_from_slice(&[v, v, v, 0]); // alpha 0, as GDI leaves it
        }
        f
    }

    #[test]
    fn compose_across_monitors_with_a_gap() {
        let (_, d) = &layouts()[1];
        let frames = [solid(2560, 1440, 10), solid(1920, 1080, 20)];
        // a region straddling the seam, starting in the gap above the left monitor
        let r = Rect::new(-100, 300, 200, 100);
        let f = compose(d, &frames, r);
        assert_eq!((f.w, f.h), (200, 100));
        assert_eq!(f.pixel(0, 0), [0, 0, 0, 0], "(-100,300): gap, transparent");
        assert_eq!(f.pixel(0, 60), [20, 20, 20, 255], "(-100,360): left monitor, opaque");
        assert_eq!(f.pixel(150, 0), [10, 10, 10, 255], "(50,300): primary");
        let whole = compose(d, &frames, d.bounds());
        assert_eq!((whole.w, whole.h), (4480, 1440));
    }

    #[test]
    fn compose_skips_a_frame_of_the_wrong_size() {
        let (_, d) = &layouts()[0];
        let f = compose(d, &[solid(100, 100, 9)], Rect::new(0, 0, 4, 4));
        assert_eq!(f.pixel(0, 0), [0, 0, 0, 0]);
    }

    #[test]
    fn upright_rotations() {
        // 3x2, pixel value = index
        let mut f = Frame::new(3, 2);
        for (i, p) in f.bgra.chunks_exact_mut(4).enumerate() {
            p[0] = i as u8;
        }
        let ids = |f: &Frame| f.bgra.chunks_exact(4).map(|p| p[0]).collect::<Vec<_>>();
        assert_eq!(ids(&f.upright(Rotation::R0)), [0, 1, 2, 3, 4, 5]);
        let r90 = f.upright(Rotation::R90);
        assert_eq!((r90.w, r90.h), (2, 3));
        assert_eq!(ids(&r90), [2, 5, 1, 4, 0, 3], "content turned counter-clockwise");
        assert_eq!(ids(&f.upright(Rotation::R180)), [5, 4, 3, 2, 1, 0]);
        let r270 = f.upright(Rotation::R270);
        assert_eq!(ids(&r270), [3, 0, 4, 1, 5, 2]);
        // 90 then 270 is the identity
        let mut back = r90.clone();
        back = back.upright(Rotation::R270);
        assert_eq!(ids(&back), ids(&f));
    }
}
