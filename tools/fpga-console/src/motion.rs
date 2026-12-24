use egui::Color32;

const MAX_DT: f32 = 0.05;
const MAX_SUBSTEP: f32 = 1.0 / 240.0;
const POSITION_EPSILON: f32 = 0.001;
const VELOCITY_EPSILON: f32 = 0.01;

/// 1D damped harmonic oscillator supporting velocity-preserving mid-flight interruption.
#[derive(Debug, Clone, Copy)]
pub struct Spring1D {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring1D {
    /// Creates a spring resting at `initial` with custom stiffness and damping constants.
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness,
            damping,
        }
    }

    /// Near-critically damped preset (~180ms visual settle) for sliding pills and segmented controls.
    pub fn snappy(initial: f32) -> Self {
        // omega_n ≈ 22.8 rad/s, zeta ≈ 0.965: crisp response without visible bounce.
        Self::new(initial, 520.0, 44.0)
    }

    /// Critically damped preset (~220ms visual settle, zero overshoot) for bars and metric cards.
    pub fn gentle(initial: f32) -> Self {
        // omega_n ≈ 17.32 rad/s, zeta = 1.0: smooth glide that never overshoots 0..1 bounds.
        Self::new(initial, 300.0, 34.64)
    }

    /// Updates the target while preserving current velocity for smooth mid-flight redirection.
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Immediately places the spring at `value` with zero velocity.
    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    /// Returns true when the spring is already at rest on its target.
    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() < POSITION_EPSILON
            && self.velocity.abs() < VELOCITY_EPSILON
    }

    /// Advances the spring by `dt` seconds. Returns `true` if still animating.
    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        if reduced_motion {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }

        if !dt.is_finite() || dt <= 0.0 {
            return true;
        }

        let clamped_dt = dt.min(MAX_DT);
        let substeps = ((clamped_dt / MAX_SUBSTEP).ceil() as u32).max(1);
        let h = clamped_dt / substeps as f32;

        // Semi-implicit (symplectic) Euler with sub-stepping guarantees stability at high stiffness.
        for _ in 0..substeps {
            let accel = (self.target - self.value) * self.stiffness - self.velocity * self.damping;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }

    /// Current simulated value.
    pub fn value(&self) -> f32 {
        self.value
    }
}

/// Frame-rate-independent exponential smoothing.
/// Returns `(next_value, still_moving)`.
pub fn exp_lerp(
    current: f32,
    target: f32,
    rate: f32,
    dt: f32,
    reduced_motion: bool,
) -> (f32, bool) {
    if reduced_motion || (target - current).abs() < POSITION_EPSILON {
        return (target, false);
    }

    if !dt.is_finite() || dt <= 0.0 {
        return (current, true);
    }

    let clamped_dt = dt.min(MAX_DT);
    let alpha = 1.0 - (-rate.max(0.0) * clamped_dt).exp();
    let next = current + (target - current) * alpha;

    if (target - next).abs() < POSITION_EPSILON {
        (target, false)
    } else {
        (next, true)
    }
}

/// Smooth cubic ease-out curve for modal entrances and micro-transitions.
pub fn ease_out_cubic(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    1.0 - (1.0 - clamped).powi(3)
}

/// Pronounced quintic ease-out curve for crisp deceleration.
pub fn ease_out_quint(t: f32) -> f32 {
    let clamped = t.clamp(0.0, 1.0);
    1.0 - (1.0 - clamped).powi(5)
}

/// Linearly interpolates two colors in premultiplied RGBA space (avoids dark fringing on alpha fades).
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    let r = (a.r() as f32 * inv + b.r() as f32 * t).round().clamp(0.0, 255.0) as u8;
    let g = (a.g() as f32 * inv + b.g() as f32 * t).round().clamp(0.0, 255.0) as u8;
    let bl = (a.b() as f32 * inv + b.b() as f32 * t).round().clamp(0.0, 255.0) as u8;
    let al = (a.a() as f32 * inv + b.a() as f32 * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_premultiplied(r, g, bl, al)
}

/// Returns `color` with its unmultiplied alpha replaced by `alpha`.
pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

/// Per-frame animation coordinator that enforces zero-idle repainting.
#[derive(Debug, Clone)]
pub struct MotionTracker {
    pub reduced_motion: bool,
    pub active: bool,
    pub time: f64,
    pub dt: f32,
}

impl Default for MotionTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl MotionTracker {
    pub fn new() -> Self {
        Self {
            reduced_motion: false,
            active: false,
            time: 0.0,
            dt: 1.0 / 60.0,
        }
    }

    /// Reads frame timing from egui and clears the active flag for this frame.
    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        let (time, stable_dt) = ctx.input(|i| (i.time, i.stable_dt));
        self.time = time;
        self.dt = if stable_dt.is_finite() && stable_dt > 0.0 {
            stable_dt.min(MAX_DT)
        } else {
            1.0 / 60.0
        };
        self.active = false;
    }

    /// Marks that at least one animation or live indicator needs another frame.
    pub fn mark_active(&mut self) {
        self.active = true;
    }

    /// Requests a repaint ONLY when animations or live indicators are active (0% idle CPU).
    pub fn finish_frame(&self, ctx: &egui::Context) {
        if self.active {
            ctx.request_repaint();
        }
    }

    /// Returns a 0..1 repeating sweep phase for shimmer effects.
    /// Returns a steady midpoint without requesting repaints in reduced-motion mode.
    pub fn shimmer_phase(&mut self, speed: f32) -> f32 {
        if self.reduced_motion {
            return 0.5;
        }
        self.mark_active();
        (self.time * speed as f64).rem_euclid(1.0) as f32
    }

    /// Returns a smooth sinusoidal breathing alpha in `[min, max]`.
    /// Returns the midpoint without requesting repaints in reduced-motion mode.
    pub fn pulse_alpha(&mut self, min: f32, max: f32, speed: f32) -> f32 {
        if self.reduced_motion {
            return (min + max) * 0.5;
        }
        self.mark_active();
        let wave = 0.5 + 0.5 * (self.time * speed as f64 * std::f64::consts::TAU).sin() as f32;
        min + (max - min) * wave
    }

    /// Convenience helper: advances a `Spring1D`, marks active if still moving, and returns its value.
    pub fn step_spring(&mut self, spring: &mut Spring1D) -> f32 {
        if spring.step(self.dt, self.reduced_motion) {
            self.mark_active();
        }
        spring.value()
    }

    /// Convenience helper: advances an exponential scalar toward `target` and marks active if moving.
    pub fn step_exp(&mut self, value: &mut f32, target: f32, rate: f32) -> f32 {
        let (next, moving) = exp_lerp(*value, target, rate, self.dt, self.reduced_motion);
        *value = next;
        if moving {
            self.mark_active();
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_cleanly_to_target() {
        let mut spring = Spring1D::snappy(0.0);
        spring.set_target(1.0);

        let dt = 1.0 / 60.0;
        let mut frames = 0;
        let mut still_moving = true;
        while still_moving && frames < 120 {
            still_moving = spring.step(dt, false);
            frames += 1;
        }

        assert!(!still_moving, "snappy spring should settle well within 2s");
        assert!(
            frames <= 35,
            "snappy spring took too many frames to settle: {frames}"
        );
        assert_eq!(spring.value(), 1.0);
        assert_eq!(spring.velocity, 0.0);
    }

    #[test]
    fn gentle_spring_does_not_overshoot() {
        let mut spring = Spring1D::gentle(0.0);
        spring.set_target(1.0);

        let dt = 1.0 / 60.0;
        let mut max_val = 0.0_f32;
        for _ in 0..90 {
            spring.step(dt, false);
            max_val = max_val.max(spring.value());
        }

        assert!(
            max_val <= 1.001,
            "critically damped gentle spring should not overshoot: max={max_val}"
        );
        assert_eq!(spring.value(), 1.0);
    }

    #[test]
    fn spring_interruption_preserves_velocity() {
        let mut spring = Spring1D::snappy(0.0);
        spring.set_target(1.0);

        // Advance partway so velocity builds up strongly toward 1.0.
        for _ in 0..4 {
            assert!(spring.step(1.0 / 60.0, false));
        }
        let vel_before = spring.velocity;
        let val_before = spring.value();
        assert!(vel_before > 1.0, "expected positive velocity before redirect");
        assert!(val_before > 0.0 && val_before < 1.0);

        // Interrupt mid-flight back to 0.0.
        spring.set_target(0.0);
        assert_eq!(
            spring.velocity, vel_before,
            "set_target must preserve velocity for smooth interruption"
        );

        // It should smoothly turn around and eventually settle at 0.0.
        let mut still_moving = true;
        for _ in 0..120 {
            still_moving = spring.step(1.0 / 60.0, false);
            if !still_moving {
                break;
            }
        }
        assert!(!still_moving);
        assert_eq!(spring.value(), 0.0);
    }

    #[test]
    fn spring_reduced_motion_snaps_instantly() {
        let mut spring = Spring1D::snappy(0.0);
        spring.set_target(3.0);

        let moving = spring.step(1.0 / 60.0, true);
        assert!(!moving);
        assert_eq!(spring.value(), 3.0);
        assert_eq!(spring.velocity, 0.0);
    }

    #[test]
    fn exp_lerp_converges_and_snaps_on_reduced_motion() {
        let (snapped, moving) = exp_lerp(0.0, 1.0, 18.0, 1.0 / 60.0, true);
        assert_eq!(snapped, 1.0);
        assert!(!moving);

        let mut val = 0.0;
        let mut still_moving = true;
        let mut steps = 0;
        while still_moving && steps < 120 {
            let (next, m) = exp_lerp(val, 1.0, 20.0, 1.0 / 60.0, false);
            val = next;
            still_moving = m;
            steps += 1;
        }
        assert!(!still_moving);
        assert_eq!(val, 1.0);
        assert!(steps > 5 && steps < 40);
    }

    #[test]
    fn motion_tracker_stays_idle_under_reduced_motion() {
        let mut tracker = MotionTracker {
            reduced_motion: true,
            active: false,
            time: 1.25,
            dt: 1.0 / 60.0,
        };
        let phase = tracker.shimmer_phase(1.0);
        let alpha = tracker.pulse_alpha(0.2, 0.8, 1.0);
        assert!((phase - 0.5).abs() < 1e-6);
        assert!((alpha - 0.5).abs() < 1e-6);
        assert!(!tracker.active);

        tracker.reduced_motion = false;
        let _ = tracker.shimmer_phase(1.0);
        assert!(tracker.active);
    }

    #[test]
    fn easing_and_color_lerp_endpoints() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert!(ease_out_cubic(0.5) > 0.5);

        assert_eq!(ease_out_quint(0.0), 0.0);
        assert_eq!(ease_out_quint(1.0), 1.0);
        assert!(ease_out_quint(0.5) > ease_out_cubic(0.5));

        let a = Color32::from_rgb(10, 20, 30);
        let b = Color32::from_rgb(110, 120, 130);
        assert_eq!(lerp_color(a, b, 0.0), a);
        assert_eq!(lerp_color(a, b, 1.0), b);
        assert_eq!(lerp_color(a, b, 0.5), Color32::from_rgb(60, 70, 80));
    }
}
