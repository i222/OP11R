//! The wanderer's cloak: a sheet of cloth hung from a collar round his shoulders, open at the front, falling to his
//! calf. It is a grid of points held together by threads of fixed length, pulled down by its own weight and pushed by
//! the air it moves through, so running lifts it out behind and a gust takes it sideways. The body under it is a few
//! rounded sticks the cloth cannot enter, and the hat's brim keeps it under the brim.
//!
//! The reference's cloth is sized in its scene's metres, which are the body's metres. Here the body is scaled to the
//! player's height, so the cloth's own lengths (its threads, its collar, the sticks' radii and the stand-off it keeps
//! from the body) are scaled by the same factor. Gravity, wind and the ground are the world's and are not scaled.

use glam::{Mat4, Vec2, Vec3};

use super::{BodyFrame, Card, NO_SPLIT, palette};
use crate::engine::{
    character::skin::CharacterSkin,
    contracts::figure::{FigureVertex, PALETTE_CLOAK},
    paint::Dab,
    world::WorldWind,
};

const COLS: usize = 19;
const ROWS: usize = 14;
/// Metres of cloth from one row to the next, in body metres.
const DROP: f32 = 0.088;
/// One physics step, in seconds.
const STEP: f32 = 1.0 / 120.0;
/// The most steps a frame runs: a long frame does not make the cloth run faster.
const MAX_STEPS: usize = 6;
/// Constraint passes per step.
const PASSES: usize = 7;
/// Squares of cloth, each of which gets a dab.
const SQUARES: usize = (COLS - 1) * (ROWS - 1);

/// The body the cloth lies on: a stick between two joints, with its radius in body metres.
const STICKS: [(&str, &str, f32); 12] = [
    ("pelvis", "spine_03", 0.165),
    ("spine_03", "neck_01", 0.15),
    ("upperarm_l", "upperarm_r", 0.115),
    ("upperarm_l", "lowerarm_l", 0.075),
    ("lowerarm_l", "hand_l", 0.06),
    ("upperarm_r", "lowerarm_r", 0.075),
    ("lowerarm_r", "hand_r", 0.06),
    ("thigh_l", "calf_l", 0.105),
    ("calf_l", "foot_l", 0.075),
    ("thigh_r", "calf_r", 0.105),
    ("calf_r", "foot_r", 0.075),
    ("pelvis", "pelvis", 0.19),
];

/// A thread between two points of the cloth, by index: its rest length and how stiffly it pulls.
#[derive(Clone, Copy, Debug)]
struct Thread {
    a: usize,
    b: usize,
    rest: f32,
    stiffness: f32,
}

#[derive(Clone, Copy, Debug)]
struct Stick {
    a: usize,
    b: usize,
    radius: f32,
}

#[derive(Clone, Debug)]
pub(super) struct Cloak {
    scale: f32,
    /// The upper arms, neck and spine the collar is read from.
    upper_arms: [usize; 2],
    neck: usize,
    spine: usize,
    sticks: Vec<Stick>,
    threads: Vec<Thread>,
    /// The cloth's points in world metres, row by row from the collar: point `i + j * COLS` is column `i`, row `j`.
    points: Vec<Vec3>,
    previous: Vec<Vec3>,
    normals: Vec<Vec3>,
    /// Where each column of the collar hangs, this frame and the last.
    collar: Vec<Vec3>,
    collar_before: Vec<Vec3>,
    /// The sticks' ends, this frame and the last.
    ends: Vec<[Vec3; 2]>,
    ends_before: Vec<[Vec3; 2]>,
    /// The collar's basis: across the shoulders, up the neck, and out of the back.
    across: Vec3,
    up: Vec3,
    out: Vec3,
    hat: Mat4,
    hat_inverse: Mat4,
    started: bool,
    /// The cloth's own clock, which runs the ripples down it.
    time: f32,
    /// Time from the frames that has not yet been spent on a step.
    left: f32,
}

impl Cloak {
    pub(super) fn new(skin: &CharacterSkin, scale: f32) -> Option<Self> {
        let joint = |name: &str| skin.joint_index(name);
        let sticks = STICKS
            .iter()
            .map(|&(a, b, radius)| {
                Some(Stick {
                    a: joint(a)?,
                    b: joint(b)?,
                    radius,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let upper_arms = [joint("upperarm_l")?, joint("upperarm_r")?];
        Some(Self::build(
            scale,
            upper_arms,
            joint("neck_01")?,
            joint("spine_02")?,
            sticks,
        ))
    }

    fn build(
        scale: f32,
        upper_arms: [usize; 2],
        neck: usize,
        spine: usize,
        sticks: Vec<Stick>,
    ) -> Self {
        // The cloth as it was cut: a cone flaring out from the collar. The threads are measured from this.
        let mut rest = Vec::with_capacity(COLS * ROWS);
        for j in 0..ROWS {
            for i in 0..COLS {
                let angle_i = angle(i);
                let flare = 1.0 + 0.06 * j as f32;
                rest.push(
                    Vec3::new(
                        angle_i.sin() * 0.225 * flare,
                        -(j as f32) * DROP * 0.93,
                        -angle_i.cos() * 0.16 * flare,
                    ) * scale,
                );
            }
        }

        let mut threads = Vec::new();
        for j in 0..ROWS {
            for i in 0..COLS {
                let k = i + j * COLS;
                if i + 1 < COLS {
                    threads.push(thread(&rest, k, k + 1, 1.0));
                }
                if j + 1 < ROWS {
                    threads.push(thread(&rest, k, k + COLS, 1.0));
                }
                if i + 1 < COLS && j + 1 < ROWS {
                    threads.push(thread(&rest, k, k + COLS + 1, 0.6));
                    threads.push(thread(&rest, k + 1, k + COLS, 0.6));
                }
                if i + 2 < COLS {
                    threads.push(thread(&rest, k, k + 2, 0.25));
                }
                if j + 2 < ROWS {
                    threads.push(thread(&rest, k, k + 2 * COLS, 0.25));
                }
            }
        }

        let count = COLS * ROWS;
        Self {
            scale,
            upper_arms,
            neck,
            spine,
            ends: vec![[Vec3::ZERO; 2]; sticks.len()],
            ends_before: vec![[Vec3::ZERO; 2]; sticks.len()],
            sticks,
            threads,
            points: vec![Vec3::ZERO; count],
            previous: vec![Vec3::ZERO; count],
            normals: vec![Vec3::Y; count],
            collar: vec![Vec3::ZERO; COLS],
            collar_before: vec![Vec3::ZERO; COLS],
            across: Vec3::X,
            up: Vec3::Y,
            out: Vec3::Z,
            hat: Mat4::IDENTITY,
            hat_inverse: Mat4::IDENTITY,
            started: false,
            time: 0.0,
            left: 0.0,
        }
    }

    /// Moves the cloth on by `dt` seconds, with the body and the hat as they are this frame.
    pub(super) fn update(
        &mut self,
        dt: f32,
        body: &BodyFrame,
        hat: Mat4,
        clock: f32,
        ground: &dyn Fn(Vec2) -> f32,
    ) {
        if !self.started {
            self.start(body, hat);
            return;
        }
        self.read_body(body, hat);
        // A jump of more than a couple of metres is a teleport: hang the cloth afresh.
        if self.collar[0].distance(self.collar_before[0]) > 2.0 {
            self.started = false;
            self.start(body, hat);
            return;
        }
        self.advance(dt, clock, ground);
    }

    /// Adds the cloth's triangles, two to a square, in world space.
    pub(super) fn push_triangles(&self, out: &mut Vec<FigureVertex>) {
        out.reserve(SQUARES * 6);
        for j in 0..ROWS - 1 {
            for i in 0..COLS - 1 {
                let k = i + j * COLS;
                for index in [k, k + COLS, k + 1, k + 1, k + COLS, k + COLS + 1] {
                    let (column, row) = (index % COLS, index / COLS);
                    out.push(FigureVertex {
                        position: self.points[index].to_array(),
                        normal: self.normals[index].to_array(),
                        alpha: 1.0,
                        // The reference paints the cloth from its uv, at 0.6 of it.
                        bind: [
                            column as f32 / (COLS - 1) as f32 * 2.2 * 0.6,
                            row as f32 / (ROWS - 1) as f32 * 1.6 * 0.6,
                            0.0,
                        ],
                        palette: PALETTE_CLOAK,
                        lower: PALETTE_CLOAK,
                        split: NO_SPLIT,
                        grain: 1.4,
                    });
                }
            }
        }
    }

    /// One dab on each square of the cloth, laid down the fall of it, lit by the world's `sun`.
    pub(super) fn push_dabs(&self, scale: f32, camera: Vec3, sun: Vec3, out: &mut Vec<Dab>) {
        out.reserve(SQUARES);
        for j in 0..ROWS - 1 {
            for i in 0..COLS - 1 {
                let a = i + j * COLS;
                let (b, c, e) = (a + 1, a + COLS, a + COLS + 1);
                let centre =
                    (self.points[a] + self.points[b] + self.points[c] + self.points[e]) * 0.25;
                let seed = (j * (COLS - 1) + i) as f32;
                let random = palette::hash4(seed * 1.9 + 7.0);
                // The cloth's back is turned to the eye as far as its colour goes: it is lit as its front.
                let mut normal = self.normals[a].normalize_or_zero();
                if normal.dot(camera - centre) < 0.0 {
                    normal = -normal;
                }
                // C7: cloth lifted off pure shade. Measured on this rig, the
                // side away from the sun sat at lit 0.00 (75% of dabs in the
                // shade tone); the reference cloak reads half/light from
                // every side. Body and skin keep the plain curve.
                let lit = 0.30 + 0.70 * palette::lit(normal, sun);
                let colour = palette::paint3(&palette::CLOAK, lit, random.x);
                let colour = palette::bounced(colour, normal, lit);
                let colour = palette::jitter(colour, Vec3::new(random.y, random.z, random.w), 0.35);
                out.push(
                    Card {
                        position: centre,
                        direction: self.points[c] - self.points[a],
                        size: Vec2::new(0.105, 0.19) * (0.8 + 0.4 * random.y) * scale,
                        colour,
                        secondary: colour * 1.3 + Vec3::new(0.0, 0.02, 0.04),
                        seed,
                        marks: 4.0,
                        eye: (camera - centre).normalize_or_zero(),
                        lift: 0.2,
                        min_pixels: Vec2::new(3.0, 7.0),
                        max_pixels: Vec2::new(200.0, 500.0),
                    }
                    .into_dab(),
                );
            }
        }
    }

    fn start(&mut self, body: &BodyFrame, hat: Mat4) {
        self.read_body(body, hat);
        self.hang();
        self.started = true;
    }

    /// Reads the collar, the sticks and the hat from the body this frame. The old values are kept for the step.
    fn read_body(&mut self, body: &BodyFrame, hat: Mat4) {
        self.collar_before.copy_from_slice(&self.collar);
        self.ends_before.copy_from_slice(&self.ends);
        self.hat = hat;
        self.hat_inverse = hat.inverse();

        let [left, right] = self.upper_arms.map(|joint| body.joint(joint));
        let mut across = left - right;
        let half = across.length() / 2.0;
        across = across.normalize_or_zero();
        let mut centre = (left + right) * 0.5;

        let neck = body.joint(self.neck);
        let spine = body.joint(self.spine);
        let mut up = (neck - spine).normalize_or_zero();
        let out = across.cross(up).normalize_or_zero();
        up = out.cross(across);
        let s = self.scale;
        centre += up * (0.075 * s) + out * (-0.01 * s);

        for i in 0..COLS {
            let t = angle(i);
            // The collar sits on the shoulders and dips a little at the front.
            let dip = -0.05 * s * (t.abs() - 1.5).max(0.0);
            self.collar[i] = centre + across * t.sin() * (half + 0.04 * s)
                - out * t.cos() * (0.15 * s)
                + up * dip;
        }
        for (end, stick) in self.ends.iter_mut().zip(&self.sticks) {
            *end = [body.joint(stick.a), body.joint(stick.b)];
        }
        self.across = across;
        self.up = up;
        self.out = out;
    }

    /// Hangs the cloth from the collar as it was cut, and makes the old positions match it.
    fn hang(&mut self) {
        let s = self.scale;
        for j in 0..ROWS {
            for i in 0..COLS {
                let k = i + j * COLS;
                let t = angle(i);
                let stand_off = 0.015 * s * j as f32;
                let collar = self.collar[i];
                let offset = (self.across * t.sin() - self.out * t.cos()) * stand_off;
                self.points[k] = Vec3::new(
                    collar.x + offset.x,
                    collar.y - j as f32 * DROP * 0.93 * s,
                    collar.z + offset.z,
                );
            }
        }
        self.previous.copy_from_slice(&self.points);
        self.collar_before.copy_from_slice(&self.collar);
        self.ends_before.copy_from_slice(&self.ends);
        self.compute_normals();
    }

    /// Runs the physics over `dt`, in whole steps, with the collar and sticks as `read_body` set them.
    fn advance(&mut self, dt: f32, clock: f32, ground: &dyn Fn(Vec2) -> f32) {
        self.left += dt.min(0.05);
        let steps = ((self.left / STEP).floor() as usize).min(MAX_STEPS);
        if steps == 0 {
            return;
        }
        self.left -= steps as f32 * STEP;
        let wind = WorldWind::new(clock);
        for step in 0..steps {
            let u = (step + 1) as f32 / steps as f32;
            self.time += STEP;
            self.compute_normals();
            for j in 1..ROWS {
                for i in 0..COLS {
                    self.verlet(i, j, wind);
                }
            }
            // The collar is held to the shoulders.
            for i in 0..COLS {
                self.points[i] = self.collar_before[i].lerp(self.collar[i], u);
            }
            for pass in 0..PASSES {
                self.relax_threads();
                if pass % 2 == 0 {
                    self.collide(u, ground);
                }
            }
            self.collide(u, ground);
        }
        self.compute_normals();
    }

    /// Verlet step for one point: its own weight and the air it is in, with damping.
    fn verlet(&mut self, i: usize, j: usize, wind: WorldWind) {
        let k = i + j * COLS;
        let position = self.points[k];
        let velocity = (position - self.previous[k]) * 0.992;
        // The air the cloth meets: the wind less its own speed, felt across the face of the cloth.
        let relative = wind.air_at(position) - velocity / STEP;
        let normal = self.normals[k];
        let speed = relative.length();
        // The air drags the cloth along and sends ripples down it that grow toward the hem.
        let flutter = (self.time * 11.0 - j as f32 * 0.85 + i as f32 * 0.7).sin()
            * 0.45
            * speed
            * (j as f32 / ROWS as f32);
        let acceleration = Vec3::new(
            normal.x * flutter + relative.x * 1.45,
            -9.8 + normal.y * flutter + relative.y * 0.5,
            normal.z * flutter + relative.z * 1.45,
        );
        self.previous[k] = position;
        self.points[k] = position + velocity + acceleration * (STEP * STEP);
    }

    /// One pass over the threads. They pull when stretched and barely push when slack: cloth folds, it does not spring.
    fn relax_threads(&mut self) {
        for index in 0..self.threads.len() {
            let Thread {
                a,
                b,
                rest,
                stiffness,
            } = self.threads[index];
            let delta = self.points[b] - self.points[a];
            let length = delta.length();
            // The reference divides by `hypot(...) || 1e-6`: zero, and NaN, count as no length at all.
            let length = if length > 0.0 { length } else { 1e-6 };
            // Threads barely push when slack.
            let gain = if length > rest {
                stiffness
            } else {
                stiffness * 0.12
            };
            let pull = (length - rest) / length * gain;
            let pinned_a = a < COLS;
            let pinned_b = b < COLS;
            if pinned_a && pinned_b {
                continue;
            }
            let weight_a = if pinned_a {
                0.0
            } else if pinned_b {
                1.0
            } else {
                0.5
            };
            let weight_b = if pinned_b {
                0.0
            } else if pinned_a {
                1.0
            } else {
                0.5
            };
            self.points[a] += delta * (pull * weight_a);
            self.points[b] -= delta * (pull * weight_b);
        }
    }

    /// Pushes every point of the cloth (not the collar) out of the sticks and the hat's brim, and above the ground.
    fn collide(&mut self, u: f32, ground: &dyn Fn(Vec2) -> f32) {
        for k in COLS..self.points.len() {
            for (stick, (before, now)) in self
                .sticks
                .iter()
                .zip(self.ends_before.iter().zip(&self.ends))
            {
                let a = before[0].lerp(now[0], u);
                let b = before[1].lerp(now[1], u);
                let radius = (stick.radius + 0.022) * self.scale;
                let axis = b - a;
                let length_squared = axis.length_squared();
                let t = if length_squared > 1e-8 {
                    ((self.points[k] - a).dot(axis) / length_squared).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let offset = self.points[k] - a - axis * t;
                let distance_squared = offset.length_squared();
                if distance_squared < radius * radius && distance_squared > 1e-10 {
                    let distance = distance_squared.sqrt();
                    self.points[k] += offset * ((radius - distance) / distance);
                }
            }

            // In the hat's own space the brim is a shallow cone, and the cloth is put back under it.
            let local = self.hat_inverse.transform_point3(self.points[k]);
            let r = (local.x * local.x + local.z * local.z).sqrt();
            if r < 0.43 {
                let shelf = if r < 0.125 { 0.0 } else { -(r - 0.125) * 0.42 };
                let under = shelf - 0.05;
                if local.y > under && local.y < under + 0.35 {
                    // The hat's up axis in the world: one hat metre along it is a world step along it.
                    self.points[k] += self.hat.y_axis.truncate() * (under - local.y);
                }
            }

            let floor = ground(Vec2::new(self.points[k].x, self.points[k].z)) + 0.04;
            if self.points[k].y < floor {
                self.points[k].y = floor;
            }
        }
    }

    /// The normals of the cloth, from the points around each: they point out of the back of the cloak.
    fn compute_normals(&mut self) {
        for j in 0..ROWS {
            for i in 0..COLS {
                let k = i + j * COLS;
                let left = i.saturating_sub(1) + j * COLS;
                let right = (i + 1).min(COLS - 1) + j * COLS;
                let up = i + j.saturating_sub(1) * COLS;
                let down = i + (j + 1).min(ROWS - 1) * COLS;
                let across = self.points[right] - self.points[left];
                let along = self.points[down] - self.points[up];
                self.normals[k] = across.cross(along).normalize_or_zero();
            }
        }
    }
}

/// Where column `i` sits round the collar, from the middle of the back to most of the way round to the front.
fn angle(i: usize) -> f32 {
    ((i as f32 / (COLS - 1) as f32) * 2.0 - 1.0) * 2.45
}

fn thread(rest: &[Vec3], a: usize, b: usize, stiffness: f32) -> Thread {
    Thread {
        a,
        b,
        rest: (rest[a] - rest[b]).length(),
        stiffness,
    }
}

#[cfg(test)]
mod tests {
    use glam::{Vec2, Vec3};

    use super::{COLS, Cloak, ROWS, SQUARES, Stick};
    use crate::engine::world::WorldWind;

    /// A cloak on a rig of its own, hung from a collar at 1.45 m: the shoulders across x, the back at +z.
    fn hung() -> Cloak {
        let mut cloak = Cloak::build(1.0, [0, 1], 2, 3, vec![]);
        cloak.across = Vec3::X;
        cloak.up = Vec3::Y;
        cloak.out = Vec3::Z;
        for i in 0..COLS {
            let t = super::angle(i);
            cloak.collar[i] = Vec3::new(t.sin() * 0.2, 1.45, -t.cos() * 0.15);
        }
        cloak.hang();
        cloak.started = true;
        cloak
    }

    fn still_ground(_: Vec2) -> f32 {
        0.0
    }

    #[test]
    fn the_cloth_stays_finite_and_near_its_collar_in_wind() {
        let mut cloak = hung();
        let mut clock = 0.0;
        for _ in 0..600 {
            cloak.advance(1.0 / 60.0, clock, &still_ground);
            clock += 1.0 / 60.0;
        }
        for (k, point) in cloak.points.iter().enumerate() {
            assert!(point.is_finite(), "point {k} is {point:?}");
            let collar = cloak.collar[k % COLS];
            assert!(
                point.distance(collar) < 2.0,
                "point {k} is {:.2} m from its collar",
                point.distance(collar)
            );
        }
    }

    #[test]
    fn the_threads_hold_the_cloth_together() {
        let mut cloak = hung();
        let mut clock = 0.0;
        for _ in 0..600 {
            cloak.advance(1.0 / 60.0, clock, &still_ground);
            clock += 1.0 / 60.0;
        }
        for thread in &cloak.threads {
            let length = cloak.points[thread.b].distance(cloak.points[thread.a]);
            assert!(
                length < thread.rest * 1.5 + 0.02,
                "thread {}-{} stretched to {length:.3} from {:.3}",
                thread.a,
                thread.b,
                thread.rest
            );
        }
    }

    #[test]
    fn the_cloth_never_goes_under_the_ground() {
        let mut cloak = hung();
        let floor = |_: Vec2| 0.5;
        for _ in 0..120 {
            cloak.advance(1.0 / 60.0, 0.0, &floor);
        }
        for point in cloak.points.iter().skip(COLS) {
            assert!(point.y >= 0.54 - 1e-5, "{point:?} is under the ground");
        }
    }

    #[test]
    fn a_stick_pushes_the_cloth_out_to_its_radius() {
        let mut cloak = Cloak::build(
            1.0,
            [0, 1],
            2,
            3,
            vec![Stick {
                a: 0,
                b: 1,
                radius: 0.2,
            }],
        );
        cloak.ends = vec![[Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 2.0, 0.0)]];
        cloak.ends_before = cloak.ends.clone();
        cloak.points[COLS] = Vec3::new(0.05, 1.0, 0.0);
        cloak.collide(1.0, &|_: Vec2| -10.0);
        let radial = Vec2::new(cloak.points[COLS].x, cloak.points[COLS].z).length();
        assert!(radial >= 0.2 + 0.022 - 1e-4, "pushed only to {radial}");
    }

    #[test]
    fn the_wind_blows_downwind_and_stays_finite() {
        for (x, z, t) in [(0.0, 0.0, 0.0), (30.0, -12.0, 4.5), (-200.0, 90.0, 61.0)] {
            let wind = WorldWind::new(t).air_at(Vec3::new(x, 1.0, z));
            assert!(wind.is_finite());
            // Its ground component always runs down the wind, at least at the calm 0.4 m/s.
            assert!(wind.x * WorldWind::DIRECTION.x + wind.z * WorldWind::DIRECTION.y > 0.0);
        }
    }

    #[test]
    fn cloak_side_away_from_the_sun_keeps_half_tone_without_flattening_the_sun_side() {
        let mut cloak = hung();
        let mut clock = 0.0;
        for _ in 0..600 {
            cloak.advance(1.0 / 60.0, clock, &still_ground);
            clock += 1.0 / 60.0;
        }
        let sun = Vec3::new(-0.44, 0.5, -0.75).normalize();
        // Mirrors push_dabs: flip the normal to the camera, then the C7 lift.
        let lifted = |cloak: &Cloak, camera: Vec3| {
            let mut lits = Vec::new();
            for j in 0..ROWS - 1 {
                for i in 0..COLS - 1 {
                    let a = i + j * COLS;
                    let centre = (cloak.points[a]
                        + cloak.points[a + 1]
                        + cloak.points[a + COLS]
                        + cloak.points[a + COLS + 1])
                        * 0.25;
                    let mut normal = cloak.normals[a].normalize_or_zero();
                    if normal.dot(camera - centre) < 0.0 {
                        normal = -normal;
                    }
                    lits.push(0.30 + 0.70 * super::palette::lit(normal, sun));
                }
            }
            lits.sort_by(|a, b| a.partial_cmp(b).unwrap());
            lits
        };
        // Rig front (+z) faces away from this sun: before the lift its
        // median was 0.00; now it should sit at the half-tone edge.
        let away = lifted(&cloak, Vec3::new(0.0, 1.5, 5.0));
        let mid = away.len() / 2;
        assert!(
            away[0] >= 0.29 && away[mid] >= 0.28 && away[mid] < 0.45,
            "away side should hold half-tone, got min {:.2} median {:.2}",
            away[0],
            away[mid]
        );
        // Rig back (-z) faces the sun: still bright, not flattened.
        let toward = lifted(&cloak, Vec3::new(0.0, 1.5, -5.0));
        assert!(
            toward[mid] >= 0.8,
            "sun side should stay in the light tone, median {:.2}",
            toward[mid]
        );
    }

    #[test]
    fn every_square_gets_a_dab_and_every_square_two_triangles() {
        let cloak = hung();
        let mut vertices = Vec::new();
        cloak.push_triangles(&mut vertices);
        assert_eq!(vertices.len(), SQUARES * 6);
        let mut dabs = Vec::new();
        let sun = Vec3::new(-0.44, 0.5, -0.75).normalize();
        cloak.push_dabs(1.0, Vec3::new(0.0, 1.5, 5.0), sun, &mut dabs);
        assert_eq!(dabs.len(), SQUARES);
        assert!(dabs.iter().all(|dab| dab.position.is_finite()));
    }
}
