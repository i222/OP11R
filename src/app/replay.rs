use glam::Vec2;

use crate::engine::physics::PhysicsState;

const SCRIPT: &[(f32, [f32; 2])] = &[
    (1.4, [0.0, 1.0]),
    (0.8, [1.0, 0.0]),
    (1.0, [0.0, 1.0]),
    (0.45, [0.0, 0.0]),
];

#[derive(Clone, Copy, Debug)]
enum ReplayStatus {
    Idle,
    Running,
    Done,
}

pub struct InputReplay {
    status: ReplayStatus,
    elapsed: f32,
    step: u32,
}

impl InputReplay {
    pub fn new() -> Self {
        Self {
            status: ReplayStatus::Idle,
            elapsed: 0.0,
            step: 0,
        }
    }

    pub fn start(&mut self, physics: &mut PhysicsState) {
        physics.reset_player();
        physics.set_move_input(Vec2::ZERO);
        self.status = ReplayStatus::Running;
        self.elapsed = 0.0;
        self.step = 0;
    }

    pub fn update(&mut self, dt: f32, physics: &mut PhysicsState) {
        if !matches!(self.status, ReplayStatus::Running) {
            return;
        }

        self.elapsed += dt;
        self.step = (self.elapsed / crate::engine::physics::FIXED_DT) as u32;
        if let Some(input) = scripted_input(self.elapsed) {
            physics.set_move_input(input);
        } else {
            physics.set_move_input(Vec2::ZERO);
            self.status = ReplayStatus::Done;
        }
    }

    pub fn status_label(&self) -> &'static str {
        match self.status {
            ReplayStatus::Idle => "idle",
            ReplayStatus::Running => "running",
            ReplayStatus::Done => "done",
        }
    }

    pub fn step(&self) -> u32 {
        self.step
    }
}

impl Default for InputReplay {
    fn default() -> Self {
        Self::new()
    }
}

fn scripted_input(elapsed: f32) -> Option<Vec2> {
    let mut start = 0.0;
    for (duration, input) in SCRIPT {
        let end = start + duration;
        if elapsed < end {
            return Some(Vec2::from_array(*input));
        }
        start = end;
    }
    None
}
