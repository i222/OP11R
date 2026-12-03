use glam::Vec2;

/// Integer identity of a world cell.
///
/// `level == 0` is the finest grid. A level `n` cell covers four level
/// `n - 1` cells, so the identity is independent of the current camera
/// origin and can be used as a stable seed/attachment key.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct CellId {
    pub level: u8,
    pub x: i32,
    pub z: i32,
}

impl CellId {
    pub const fn new(level: u8, x: i32, z: i32) -> Self {
        Self { level, x, z }
    }

    pub const fn parent(self) -> Self {
        Self::new(
            self.level.saturating_add(1),
            floor_div_two(self.x),
            floor_div_two(self.z),
        )
    }

    pub fn center(self, finest_cell_size: f32) -> Vec2 {
        let cell_size = finest_cell_size * 2.0_f32.powi(self.level as i32);
        Vec2::new(
            (self.x as f32 + 0.5) * cell_size,
            (self.z as f32 + 0.5) * cell_size,
        )
    }
}

/// The material/layer policy participates in representative selection.
///
/// Separate salts keep carpet, undergrowth and future snow/rock layers from
/// making identical choices while preserving the same camera/ring contract.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum RingLayer {
    Carpet,
    Undergrowth,
    Snow,
    Rock,
}

impl RingLayer {
    pub const ALL: [Self; 4] = [Self::Carpet, Self::Undergrowth, Self::Snow, Self::Rock];

    pub const fn code(self) -> f32 {
        match self {
            Self::Carpet => 0.0,
            Self::Undergrowth => 1.0,
            Self::Snow => 2.0,
            Self::Rock => 3.0,
        }
    }

    const fn salt(self) -> u64 {
        match self {
            Self::Carpet => 0xCA7E_7001,
            Self::Undergrowth => 0x0D3E_7002,
            Self::Snow => 0x5A0F_0003,
            Self::Rock => 0xB0C0_0004,
        }
    }
}

/// Static GPU draw policy for a camera-following procedural ground grid.
///
/// The values describe how many dab instances a ring level evaluates and the
/// screen-space/brush limits applied by its material. World modules provide
/// the scene-specific values; the renderer consumes this engine-owned contract.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingGridSpec {
    pub cells_per_side: u32,
    pub dabs_per_cell: u32,
    pub finest_cell_size: f32,
    pub levels: u8,
    pub min_pixels: Vec2,
    pub max_pixels: Vec2,
    pub brush_cells: [f32; 2],
    pub independent_dabs: bool,
}

impl RingGridSpec {
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        cells_per_side: u32,
        dabs_per_cell: u32,
        finest_cell_size: f32,
        levels: u8,
        min_pixels: Vec2,
        max_pixels: Vec2,
        brush_cells: [f32; 2],
        independent_dabs: bool,
    ) -> Self {
        Self {
            cells_per_side,
            dabs_per_cell,
            finest_cell_size,
            levels,
            min_pixels,
            max_pixels,
            brush_cells,
            independent_dabs,
        }
    }

    /// The reference's ring transition distance: `n * cell0 / 4 * 0.92`.
    pub fn near_distance(self) -> f32 {
        self.cells_per_side as f32 * self.finest_cell_size * 0.25 * 0.92
    }

    pub fn instances_per_level(self) -> u32 {
        self.cells_per_side
            .saturating_mul(self.cells_per_side)
            .saturating_mul(self.dabs_per_cell)
    }

    pub fn total_instance_slots(self) -> u64 {
        u64::from(self.instances_per_level()) * u64::from(self.levels)
    }
}

/// Camera-following policy shared by ground-like world layers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingPolicy {
    pub finest_cell_size: f32,
    pub levels: u8,
    pub cells_per_side: u32,
    pub near_distance: f32,
    pub layer: RingLayer,
}

impl RingPolicy {
    pub const fn new(
        finest_cell_size: f32,
        levels: u8,
        cells_per_side: u32,
        near_distance: f32,
        layer: RingLayer,
    ) -> Self {
        Self {
            finest_cell_size,
            levels,
            cells_per_side,
            near_distance,
            layer,
        }
    }

    #[cfg(test)]
    pub const fn debug_ground() -> Self {
        Self::new(1.0, 4, 9, 3.68, RingLayer::Carpet)
    }

    pub fn for_floor_density(layer: RingLayer, floor_density: f32) -> Self {
        // Keep the topology budget discrete: a quality change rebuilds a
        // world once, while fractional camera motion never changes it.
        let density = floor_density.clamp(0.05, 1.0);
        let (levels, cells_per_side) = if density < 0.30 {
            (3, 7)
        } else if density < 0.60 {
            (4, 9)
        } else {
            (4, 11)
        };
        Self::new(1.0, levels, cells_per_side, 3.68, layer)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingCell {
    pub id: CellId,
    pub representative: CellId,
    pub center: Vec2,
    pub growth: f32,
    pub lod: f32,
}

/// Deterministic set of representative cells around a moving camera.
///
/// The set is rebuilt only when the finest camera cell changes. Each emitted
/// cell owns one finest representative and no representative is emitted by
/// two levels. World anchors are derived from `CellId`, never from the
/// camera's fractional position.
#[derive(Clone, Debug)]
pub struct RingSet {
    policy: RingPolicy,
    origin_cell: [i32; 2],
    level_origins: Vec<[i32; 2]>,
    cells: Vec<RingCell>,
    revision: u64,
}

impl RingSet {
    pub fn new(policy: RingPolicy, camera_position: Vec2) -> Self {
        let mut set = Self {
            policy,
            origin_cell: [i32::MIN, i32::MIN],
            level_origins: Vec::new(),
            cells: Vec::new(),
            revision: 0,
        };
        set.rebuild(camera_position);
        set
    }

    /// Rebuilds topology only when the finest camera cell changes.
    ///
    /// Call `refresh` from a frame update when dynamic growth/lod values must
    /// follow fractional camera motion as well.
    pub fn update(&mut self, camera_position: Vec2) -> bool {
        let origin_cell = finest_origin(camera_position, self.policy.finest_cell_size);
        if origin_cell == self.origin_cell {
            return false;
        }

        self.rebuild(camera_position);
        true
    }

    /// Refreshes both topology and distance-dependent transition values.
    ///
    /// Keeping cell identity stable while refreshing `growth`/`lod` avoids
    /// freezing a transition until the camera crosses another integer cell.
    pub fn refresh(&mut self, camera_position: Vec2) -> bool {
        if self.update(camera_position) {
            return true;
        }

        let levels = self.policy.levels.max(1);
        let side = self.policy.cells_per_side.max(1);
        let mut changed = false;
        for cell in &mut self.cells {
            let cell_size = self.policy.finest_cell_size * 2.0_f32.powi(cell.id.level as i32);
            let distance = cell.center.distance(camera_position);
            let lod = (distance / self.policy.near_distance.max(0.001)).max(1.0);
            let growth = ring_growth(
                cell.id.level,
                levels,
                distance,
                cell_size,
                side as f32,
                self.policy.near_distance,
            );
            if (cell.growth - growth).abs() > 0.001 || (cell.lod - lod).abs() > 0.001 {
                cell.growth = growth;
                cell.lod = lod;
                changed = true;
            }
        }
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
        changed
    }

    pub fn policy(&self) -> RingPolicy {
        self.policy
    }

    pub fn origin_cell(&self) -> [i32; 2] {
        self.origin_cell
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn level_origin_cell(&self, level: u8) -> [i32; 2] {
        self.level_origins
            .get(level as usize)
            .copied()
            .unwrap_or([0, 0])
    }

    pub fn cells(&self) -> &[RingCell] {
        &self.cells
    }

    fn rebuild(&mut self, camera_position: Vec2) {
        self.origin_cell = finest_origin(camera_position, self.policy.finest_cell_size);
        self.level_origins.clear();
        self.cells.clear();

        let levels = self.policy.levels.max(1);
        let side = self.policy.cells_per_side.max(1);
        let half = (side / 2) as i32;
        self.level_origins.reserve(levels as usize);
        self.cells
            .reserve(levels as usize * side as usize * side as usize);

        for level in 0..levels {
            let cell_size = self.policy.finest_cell_size * 2.0_f32.powi(level as i32);
            let origin = [
                floor_to_i32(camera_position.x / cell_size),
                floor_to_i32(camera_position.y / cell_size),
            ];
            self.level_origins.push(origin);

            for local_z in 0..side as i32 {
                for local_x in 0..side as i32 {
                    let id = CellId::new(
                        level,
                        origin[0] + local_x - half,
                        origin[1] + local_z - half,
                    );
                    if level + 1 < levels && selected_child(id.parent(), id, self.policy.layer) {
                        continue;
                    }

                    let representative = representative_leaf(id, self.policy.layer);
                    let center = id.center(self.policy.finest_cell_size);
                    let distance = center.distance(camera_position);
                    let lod = (distance / self.policy.near_distance.max(0.001)).max(1.0);
                    let growth = ring_growth(
                        level,
                        levels,
                        distance,
                        cell_size,
                        side as f32,
                        self.policy.near_distance,
                    );
                    self.cells.push(RingCell {
                        id,
                        representative,
                        center,
                        growth,
                        lod,
                    });
                }
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }
}

fn representative_leaf(cell: CellId, layer: RingLayer) -> CellId {
    let mut current = cell;
    for level in (1..=cell.level).rev() {
        let child_level = level - 1;
        let parent = current;
        let bits = child_bits(parent, child_level, layer);
        current = CellId::new(
            child_level,
            parent.x.saturating_mul(2).saturating_add(bits[0]),
            parent.z.saturating_mul(2).saturating_add(bits[1]),
        );
    }
    current
}

fn selected_child(parent: CellId, child: CellId, layer: RingLayer) -> bool {
    let bits = child_bits(parent, child.level, layer);
    child.x == parent.x.saturating_mul(2).saturating_add(bits[0])
        && child.z == parent.z.saturating_mul(2).saturating_add(bits[1])
}

fn child_bits(parent: CellId, child_level: u8, layer: RingLayer) -> [i32; 2] {
    let mut state = layer.salt()
        ^ (parent.level as u64).wrapping_mul(0x9E37_79B9)
        ^ (child_level as u64).wrapping_mul(0x68BC_21EB)
        ^ (parent.x as i64 as u64).rotate_left(17)
        ^ (parent.z as i64 as u64).rotate_left(41);
    state = split_mix_64(state);
    [(state & 1) as i32, ((state >> 1) & 1) as i32]
}

fn finest_origin(position: Vec2, cell_size: f32) -> [i32; 2] {
    [
        floor_to_i32(position.x / cell_size.max(0.001)),
        floor_to_i32(position.y / cell_size.max(0.001)),
    ]
}

fn floor_to_i32(value: f32) -> i32 {
    value.floor().clamp(i32::MIN as f32, i32::MAX as f32) as i32
}

const fn floor_div_two(value: i32) -> i32 {
    if value >= 0 {
        value / 2
    } else {
        (value - 1) / 2
    }
}

fn ring_growth(
    level: u8,
    levels: u8,
    distance: f32,
    cell_size: f32,
    cells_per_side: f32,
    near_distance: f32,
) -> f32 {
    let lod = (distance / near_distance.max(0.001)).max(1.0);
    if level + 1 >= levels {
        let edge_distance = (cells_per_side * 0.5 * cell_size).max(0.001);
        1.0 - smoothstep(0.86, 1.0, distance / edge_distance)
    } else {
        smoothstep(0.0, 1.0, level as f32 + 1.0 - lod.log2())
    }
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn split_mix_64(mut state: u64) -> u64 {
    state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use glam::Vec2;

    use super::{CellId, RingGridSpec, RingLayer, RingPolicy, RingSet};

    #[test]
    fn ring_grid_spec_reports_checked_instance_budgets() {
        let spec = RingGridSpec::new(
            192,
            3,
            0.14,
            6,
            Vec2::new(5.0, 9.0),
            Vec2::splat(4000.0),
            [0.0, 8.0],
            true,
        );

        assert_eq!(spec.instances_per_level(), 110_592);
        assert_eq!(spec.total_instance_slots(), 663_552);
        assert!((spec.near_distance() - 6.1824).abs() < 1e-5);
    }

    #[test]
    fn parent_uses_floor_division_for_negative_cells() {
        assert_eq!(CellId::new(0, -1, -3).parent(), CellId::new(1, -1, -2));
        assert_eq!(CellId::new(0, 4, 5).parent(), CellId::new(1, 2, 2));
    }

    #[test]
    fn ring_representatives_are_unique_and_stable() {
        let policy = RingPolicy::new(1.0, 4, 9, 3.68, RingLayer::Carpet);
        let first = RingSet::new(policy, Vec2::new(-1.25, 2.75));
        let second = RingSet::new(policy, Vec2::new(-1.25, 2.75));
        let first_representatives: Vec<_> = first
            .cells()
            .iter()
            .map(|cell| cell.representative)
            .collect();
        let second_representatives: Vec<_> = second
            .cells()
            .iter()
            .map(|cell| cell.representative)
            .collect();

        assert_eq!(first_representatives, second_representatives);
        assert!(!first_representatives.is_empty());
        assert_eq!(
            first_representatives.len(),
            first_representatives.iter().collect::<HashSet<_>>().len()
        );
    }

    #[test]
    fn fractional_camera_motion_preserves_cells_until_boundary() {
        let policy = RingPolicy::debug_ground();
        let mut rings = RingSet::new(policy, Vec2::new(2.1, -1.2));
        let before = rings.cells().to_vec();

        assert!(!rings.update(Vec2::new(2.8, -1.9)));
        assert_eq!(rings.cells(), before.as_slice());
        assert!(rings.update(Vec2::new(3.0, -1.9)));
        assert_ne!(rings.cells(), before.as_slice());
    }

    #[test]
    fn refresh_updates_growth_inside_same_camera_cell() {
        let policy = RingPolicy::debug_ground();
        let mut rings = RingSet::new(policy, Vec2::new(2.1, -1.2));
        let origin = rings.origin_cell();
        let revision = rings.revision();
        let before: Vec<_> = rings.cells().iter().map(|cell| cell.growth).collect();

        assert!(rings.refresh(Vec2::new(2.8, -1.9)));
        assert_eq!(rings.origin_cell(), origin);
        assert!(rings.revision() > revision);
        assert!(
            rings
                .cells()
                .iter()
                .zip(before)
                .any(|(cell, previous)| (cell.growth - previous).abs() > 0.001)
        );
    }

    #[test]
    fn representatives_have_camera_independent_world_anchors() {
        let policy = RingPolicy::debug_ground();
        let first = RingSet::new(policy, Vec2::new(0.1, 0.1));
        let moved = RingSet::new(policy, Vec2::new(0.9, 0.9));

        let first_anchor = first.cells()[0].center;
        let moved_anchor = moved
            .cells()
            .iter()
            .find(|cell| cell.id == first.cells()[0].id)
            .map(|cell| cell.center);

        assert_eq!(moved_anchor, Some(first_anchor));
    }

    #[test]
    fn floor_density_selects_predictable_ring_budget() {
        let low = RingPolicy::for_floor_density(RingLayer::Carpet, 0.22);
        let balanced = RingPolicy::for_floor_density(RingLayer::Carpet, 0.40);
        let high = RingPolicy::for_floor_density(RingLayer::Carpet, 0.72);

        assert_eq!((low.levels, low.cells_per_side), (3, 7));
        assert_eq!((balanced.levels, balanced.cells_per_side), (4, 9));
        assert_eq!((high.levels, high.cells_per_side), (4, 11));
        assert!(
            RingSet::new(low, Vec2::ZERO).cells().len()
                < RingSet::new(balanced, Vec2::ZERO).cells().len()
        );
        assert!(
            RingSet::new(balanced, Vec2::ZERO).cells().len()
                < RingSet::new(high, Vec2::ZERO).cells().len()
        );
    }
}
