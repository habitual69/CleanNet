//! Motion: the same curves and durations as the web UI's CSS (DESIGN.md,
//! "Motion"). `--ease-out` is cubic-bezier(.16,1,.3,1); there is no bounce.
//! Every transition collapses to its end state when Windows asks for
//! reduced motion (Settings > Accessibility > Animation effects off).

use eframe::egui::{self, Id};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Solve a CSS cubic-bezier timing function for progress `t` (0..1).
pub fn cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let bx = |s: f32| {
        let u = 1.0 - s;
        3.0 * u * u * s * x1 + 3.0 * u * s * s * x2 + s * s * s
    };
    let by = |s: f32| {
        let u = 1.0 - s;
        3.0 * u * u * s * y1 + 3.0 * u * s * s * y2 + s * s * s
    };
    // Newton iterations with a bisection fallback.
    let mut s = t;
    for _ in 0..8 {
        let x = bx(s) - t;
        let u = 1.0 - s;
        let d = 3.0 * u * u * x1 + 6.0 * u * s * (x2 - x1) + 3.0 * s * s * (1.0 - x2);
        if d.abs() < 1e-6 {
            break;
        }
        s = (s - x / d).clamp(0.0, 1.0);
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    if (bx(s) - t).abs() > 1e-4 {
        for _ in 0..30 {
            s = (lo + hi) / 2.0;
            if bx(s) < t {
                lo = s;
            } else {
                hi = s;
            }
        }
    }
    by(s)
}

/// `--ease-out`.
pub fn ease_out(t: f32) -> f32 {
    cubic_bezier(0.16, 1.0, 0.3, 1.0, t)
}

/// `--ease-spring` (kept without overshoot).
pub fn ease_spring(t: f32) -> f32 {
    cubic_bezier(0.22, 1.0, 0.36, 1.0, t)
}

/// CSS `ease`.
pub fn ease(t: f32) -> f32 {
    cubic_bezier(0.25, 0.1, 0.25, 1.0, t)
}

static REDUCE: AtomicBool = AtomicBool::new(false);
static CHECKED: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, pv: *mut core::ffi::c_void, win_ini: u32) -> i32;
}

/// Windows "Animation effects" (SPI_GETCLIENTAREAANIMATION), checked every 2 s.
pub fn reduced_motion() -> bool {
    if std::env::var_os("CLEANNET_REDUCED_MOTION").is_some() {
        return true;
    }
    let now = now_ms();
    if now.saturating_sub(CHECKED.load(Ordering::Relaxed)) > 2000 {
        CHECKED.store(now, Ordering::Relaxed);
        #[cfg(windows)]
        {
            let mut on: i32 = 1;
            let ok = unsafe { SystemParametersInfoW(0x1042, 0, &mut on as *mut i32 as *mut _, 0) };
            REDUCE.store(ok != 0 && on == 0, Ordering::Relaxed);
        }
    }
    REDUCE.load(Ordering::Relaxed)
}

/// A value that eases from its previous target to a new one over `secs`.
/// Returns the current value; keeps the frame loop alive while moving.
pub fn tween(ctx: &egui::Context, id: Id, target: f32, secs: f32, curve: fn(f32) -> f32) -> f32 {
    #[derive(Clone, Copy)]
    struct T {
        from: f32,
        to: f32,
        start: f64,
    }
    let now = ctx.input(|i| i.time);
    let key = id.with("tween");
    let st: Option<T> = ctx.data(|d| d.get_temp(key));
    let Some(mut st) = st else {
        ctx.data_mut(|d| d.insert_temp(key, T { from: target, to: target, start: now }));
        return target;
    };
    if reduced_motion() || secs <= 0.0 {
        st = T { from: target, to: target, start: now };
        ctx.data_mut(|d| d.insert_temp(key, st));
        return target;
    }
    let p = ((now - st.start) as f32 / secs).clamp(0.0, 1.0);
    let current = st.from + (st.to - st.from) * curve(p);
    if (st.to - target).abs() > f32::EPSILON {
        // Retarget from wherever the value is now (interruptible).
        st = T { from: current, to: target, start: now };
        ctx.data_mut(|d| d.insert_temp(key, st));
        frame(ctx);
        return current;
    }
    if p < 1.0 {
        frame(ctx);
    }
    current
}

/// 0→1 progress of a one-shot animation started at `start` (seconds).
pub fn progress(ctx: &egui::Context, start: f64, secs: f32) -> f32 {
    if reduced_motion() {
        return 1.0;
    }
    let p = ((ctx.input(|i| i.time) - start) as f32 / secs).clamp(0.0, 1.0);
    if p < 1.0 {
        frame(ctx);
    }
    p
}

/// Time-based 0..1 hover/press amount with the CSS transition duration.
pub fn hover(ctx: &egui::Context, id: Id, on: bool, secs: f32) -> f32 {
    tween(ctx, id.with("hover"), if on { 1.0 } else { 0.0 }, secs, ease)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bezier_hits_the_ends_and_is_monotonic() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        let mut last = 0.0;
        for i in 1..=20 {
            let v = ease_out(i as f32 / 20.0);
            assert!(v >= last - 1e-4 && v <= 1.0001);
            last = v;
        }
        // The expo-like ease-out is mostly done by the middle.
        assert!(ease_out(0.5) > 0.85);
    }
}

/// Ask for the next animation frame, paced at 60 fps.
///
/// The window runs without vsync: OpenGL drivers busy-wait for vsync in
/// SwapBuffers on Windows, which cost most of a core whenever an animation
/// ran. Frames are paced here instead (Windows' compositor prevents tearing).
pub fn frame(ctx: &egui::Context) {
    frame_after(ctx, 1.0 / 60.0);
}

/// Repaint after `secs`. egui subtracts the predicted frame time from every
/// delay, which would turn a one-frame delay into an immediate repaint, so it
/// is added back here.
pub fn frame_after(ctx: &egui::Context, secs: f32) {
    let dt = ctx.input(|i| i.predicted_dt).clamp(0.0, 0.1);
    ctx.request_repaint_after(std::time::Duration::from_secs_f32(secs + dt));
}
