//! Positions are in millimetres on the XZ floor. The camera follows the
//! line between the fighters, with lag integrated once per simulation tick.
use glam::{Vec2, Vec3};

pub const OPENING: f32 = 2810.;
pub const MIN_GAP: f32 = 850.;
const MAX_GAP: f32 = 5700.;
pub const RADIUS: f32 = 4640.;

pub fn world(p: Vec2, height: f32) -> Vec3 {
    Vec3::new(p.x * 0.001, height, p.y * 0.001)
}

pub fn yaw(axis: Vec2) -> f32 {
    (-axis.y).atan2(axis.x)
}

pub fn constrain(mut positions: [Vec2; 2], fallback: Vec2) -> [Vec2; 2] {
    // Project the pair back onto the floor as a unit. At a wall the other
    // player absorbs the remaining displacement instead of overlapping.
    for p in &mut positions {
        *p = p.clamp_length_max(RADIUS);
    }
    let delta = positions[1] - positions[0];
    let distance = delta.length();
    let axis = delta.try_normalize().unwrap_or(fallback);
    let half = axis * (distance.clamp(MIN_GAP, MAX_GAP) * 0.5);
    let mut mid = (positions[0] + positions[1]) * 0.5;
    if distance < MIN_GAP {
        let along = mid.dot(axis);
        let side = (mid - axis * along).clamp_length_max((RADIUS * RADIUS - half.length_squared()).sqrt());
        let allowance = ((RADIUS * RADIUS - side.length_squared()).sqrt() - MIN_GAP * 0.5).max(0.);
        mid = side + axis * along.clamp(-allowance, allowance);
    }
    [mid - half, mid + half]
}

#[derive(Clone, Copy)]
pub struct Camera {
    pub center: Vec2,
    axis: Vec2,
    gap: f32,
    lift: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { center: Vec2::ZERO, axis: Vec2::X, gap: OPENING, lift: 0. }
    }
}

impl Camera {
    pub fn follow(&mut self, [a, b]: [Vec2; 2], lift: f32) {
        let mid = (a + b) * 0.5;
        let gap = a.distance(b);
        let axis = (b - a) / gap;
        self.center = mid + (self.center - mid).clamp_length_max(315.) * 0.84;
        // Filtering direction vectors avoids a full turn at the +/- pi seam.
        self.axis = self.axis.lerp(axis, 0.20).normalize_or(axis);
        let weight = if gap > self.gap { 0.18 } else { 0.11 };
        self.gap += (gap - self.gap) * weight;
        self.lift += (lift - self.lift) * if lift > self.lift { 0.23 } else { 0.11 };
    }

    /// Which way is right on the screen.
    pub fn right(&self) -> Vec2 {
        self.axis
    }

    /// Keeps a crowd in view from the side it began on.
    pub fn crowd(&mut self, at: &[Vec2], lift: f32) {
        let (mut low, mut high) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
        for p in at {
            let p = Vec2::new(p.dot(self.axis), p.dot(self.axis.perp()));
            (low, high) = (low.min(p), high.max(p));
        }
        if !low.is_finite() {
            return;
        }
        let mid = (low + high) * 0.5;
        let mid = self.axis * mid.x + self.axis.perp() * mid.y;
        self.center += (mid - self.center) * 0.12;
        let gap = (high.x - low.x).max((high.y - low.y) * 1.3).max(OPENING);
        self.gap += (gap - self.gap) * 0.1;
        self.lift += (lift - self.lift) * 0.12;
    }

    /// How wide it looks, in millimetres.
    pub fn width(&self) -> f32 {
        self.gap
    }

    pub fn frame(&self, aspect: f32, gap: f32) -> (Vec3, f32, f32, f32) {
        // Aim for about 2/3 of the frame in the clinch, 46% at the
        // opening mark and 29% at range, measured in PS2 practice mode.
        let spread = (self.gap - MIN_GAP) / (OPENING - MIN_GAP);
        let far = ((self.gap - OPENING) / (MAX_GAP - OPENING)).clamp(0., 1.);
        let near = spread.clamp(0., 1.);
        let pitch = 0.105 + 0.036 * near + far * 0.125;
        let height = 1.13 + 0.14 * near + self.lift * 0.30;
        let distance = 3.59 + 1.46 * near + 3.08 * far + self.lift * 0.72;
        let safe = (gap * 0.001 + 1.68) * 1.29 / aspect.max(1.);
        (world(self.center, height), distance.max(safe), yaw(self.axis), pitch)
    }
}
