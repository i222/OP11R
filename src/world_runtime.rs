use glam::{Vec2, Vec3};

use crate::{
    ground_ring::GroundRingLayer,
    representation_lod::{RepresentationLodFrame, RepresentationObject},
    ring_lod::{RingLayer, RingPolicy, RingSet},
    surface_field::{SurfaceField, SurfaceRaster},
    world::{WorldDefinition, WorldFrame},
    world_layout::WorldLayout,
    world_packets::{PhysicsPacket, RepresentationRenderPacket, WorldRenderPacket},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorldBuildStage {
    Surface,
    Layout,
    RenderPacket,
    PhysicsPacket,
    Ring,
}

impl WorldBuildStage {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Surface => "surface",
            Self::Layout => "layout",
            Self::RenderPacket => "render-packet",
            Self::PhysicsPacket => "physics-packet",
            Self::Ring => "ring",
        }
    }
}

/// CPU-side owner of one built world snapshot.
///
/// `WorldRuntime` deliberately does not own `wgpu` objects or Rapier state.
/// It builds deterministic world data once, updates camera-following policies,
/// and exposes immutable packets to those adapters.
pub struct WorldRuntime {
    definition: WorldDefinition,
    surface_field: SurfaceField,
    surface_raster: SurfaceRaster,
    layout: WorldLayout,
    render_packet: WorldRenderPacket,
    physics_packet: PhysicsPacket,
    representation_objects: Vec<RepresentationObject>,
    representation_lod: RepresentationLodFrame,
    representation_packets: Vec<RepresentationRenderPacket>,
    ring_set: RingSet,
    ground_ring: GroundRingLayer,
    undergrowth_ring_set: RingSet,
    undergrowth_ring: GroundRingLayer,
    combined_ring_cells: Vec<crate::ground_ring::RingCellGpu>,
    frame: WorldFrame,
}

impl WorldRuntime {
    #[allow(dead_code)]
    pub fn build(definition: WorldDefinition) -> Self {
        Self::build_with_progress(definition, |_, _| {})
    }

    pub fn build_with_progress(
        definition: WorldDefinition,
        mut progress: impl FnMut(WorldBuildStage, f32),
    ) -> Self {
        let surface_field = SurfaceField::from_config(definition.config);
        progress(WorldBuildStage::Surface, 0.0);
        let surface_raster = surface_field
            .rasterize_with_progress(definition.config.surface_resolution, |fraction| {
                progress(WorldBuildStage::Surface, fraction)
            });
        progress(WorldBuildStage::Surface, 1.0);

        progress(WorldBuildStage::Layout, 0.0);
        let layout = WorldLayout::new_with_generation(&surface_raster, definition.generation());
        progress(WorldBuildStage::Layout, 1.0);

        progress(WorldBuildStage::RenderPacket, 0.0);
        let render_packet = WorldRenderPacket::from_layout(&layout, &surface_raster);
        let representation_objects: Vec<_> = render_packet.representation_objects().collect();
        let representation_lod = RepresentationLodFrame::new(
            render_packet.representation_lod_policy(),
            Vec3::ZERO,
            &representation_objects,
        );
        let representation_packets = representation_packets(&render_packet, &representation_lod);
        progress(WorldBuildStage::RenderPacket, 1.0);

        progress(WorldBuildStage::PhysicsPacket, 0.0);
        let physics_packet = PhysicsPacket::from_layout(&layout, &surface_raster);
        progress(WorldBuildStage::PhysicsPacket, 1.0);

        progress(WorldBuildStage::Ring, 0.0);
        let floor_density = definition.config.floor_density;
        let ring_set = RingSet::new(
            RingPolicy::for_floor_density(RingLayer::Carpet, floor_density),
            Vec2::ZERO,
        );
        let ground_ring = GroundRingLayer::new(&surface_raster, &ring_set);
        let undergrowth_ring_set = RingSet::new(
            RingPolicy::for_floor_density(RingLayer::Undergrowth, floor_density),
            Vec2::ZERO,
        );
        let undergrowth_ring = GroundRingLayer::new(&surface_raster, &undergrowth_ring_set);
        let mut combined_ring_cells = Vec::new();
        rebuild_combined_ring_cells(&mut combined_ring_cells, &ground_ring, &undergrowth_ring);
        progress(WorldBuildStage::Ring, 1.0);

        Self {
            definition,
            surface_field,
            surface_raster,
            layout,
            render_packet,
            physics_packet,
            representation_objects,
            representation_lod,
            representation_packets,
            ring_set,
            ground_ring,
            undergrowth_ring_set,
            undergrowth_ring,
            combined_ring_cells,
            frame: WorldFrame::default(),
        }
    }

    /// Updates frame-owned world state and returns whether a ring origin moved.
    pub fn update(&mut self, frame: WorldFrame) -> bool {
        let camera = frame.camera_position;
        let representation_changed = self
            .representation_lod
            .update(camera, &self.representation_objects);
        if representation_changed {
            update_representation_packets(
                &mut self.representation_packets,
                &self.render_packet,
                &self.representation_lod,
            );
        }
        let previous_origin = self.ring_set.origin_cell();
        let ring_changed = self.ring_set.refresh(Vec2::new(camera.x, camera.z));
        if ring_changed {
            self.ground_ring
                .update(&self.surface_raster, &self.ring_set);
            self.undergrowth_ring_set
                .refresh(Vec2::new(camera.x, camera.z));
            self.undergrowth_ring
                .update(&self.surface_raster, &self.undergrowth_ring_set);
            rebuild_combined_ring_cells(
                &mut self.combined_ring_cells,
                &self.ground_ring,
                &self.undergrowth_ring,
            );
        }
        self.frame = frame;
        previous_origin != self.ring_set.origin_cell()
    }

    pub fn definition(&self) -> WorldDefinition {
        self.definition
    }

    pub fn surface_field(&self) -> &SurfaceField {
        &self.surface_field
    }

    pub fn surface_raster(&self) -> &SurfaceRaster {
        &self.surface_raster
    }

    pub fn layout(&self) -> &WorldLayout {
        &self.layout
    }

    pub fn render_packet(&self) -> &WorldRenderPacket {
        &self.render_packet
    }

    pub fn physics_packet(&self) -> &PhysicsPacket {
        &self.physics_packet
    }

    pub fn representation_lod(&self) -> &RepresentationLodFrame {
        &self.representation_lod
    }

    pub fn representation_packets(&self) -> &[RepresentationRenderPacket] {
        &self.representation_packets
    }

    pub fn ring_set(&self) -> &RingSet {
        &self.ring_set
    }

    pub fn ground_ring_cells(&self) -> &[crate::ground_ring::RingCellGpu] {
        &self.combined_ring_cells
    }

    pub fn ground_ring_revision(&self) -> u64 {
        self.ground_ring.revision()
    }

    pub fn ring_layer_counts(&self) -> (usize, usize) {
        (
            self.ground_ring.gpu_cells().len(),
            self.undergrowth_ring.gpu_cells().len(),
        )
    }

    pub fn frame(&self) -> WorldFrame {
        self.frame
    }
}

fn rebuild_combined_ring_cells(
    target: &mut Vec<crate::ground_ring::RingCellGpu>,
    ground_ring: &GroundRingLayer,
    undergrowth_ring: &GroundRingLayer,
) {
    target.clear();
    let required = ground_ring
        .gpu_cells()
        .len()
        .saturating_add(undergrowth_ring.gpu_cells().len());
    if target.capacity() < required {
        target.reserve(required - target.capacity());
    }
    target.extend_from_slice(ground_ring.gpu_cells());
    target.extend_from_slice(undergrowth_ring.gpu_cells());
}

fn representation_packets(
    render_packet: &WorldRenderPacket,
    lod: &RepresentationLodFrame,
) -> Vec<RepresentationRenderPacket> {
    render_packet
        .objects()
        .iter()
        .zip(lod.states())
        .map(|(object, state)| object.representation_packet(*state))
        .collect()
}

fn update_representation_packets(
    target: &mut [RepresentationRenderPacket],
    render_packet: &WorldRenderPacket,
    lod: &RepresentationLodFrame,
) {
    debug_assert_eq!(target.len(), render_packet.objects().len());
    debug_assert_eq!(target.len(), lod.states().len());
    for ((packet, object), state) in target
        .iter_mut()
        .zip(render_packet.objects())
        .zip(lod.states())
    {
        *packet = object.representation_packet(*state);
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::{WorldBuildStage, WorldRuntime};
    use crate::world::{WorldDefinition, WorldFrame};

    #[test]
    fn build_has_one_shared_surface_layout_and_packet_source() {
        let runtime = WorldRuntime::build(WorldDefinition::autumn_stage1());

        assert_eq!(
            runtime.surface_raster().resolution(),
            WorldDefinition::autumn_stage1().config.surface_resolution
        );
        assert_eq!(
            runtime.layout().objects().len(),
            runtime.physics_packet().tree_colliders().len()
        );
        assert!(
            runtime
                .render_packet()
                .dab_layers()
                .iter()
                .any(|layer| !layer.dabs().is_empty())
        );
        assert!(!runtime.render_packet().tree_vertices().is_empty());
        assert_eq!(runtime.frame(), WorldFrame::default());
    }

    #[test]
    fn stage2_build_uses_reference_scale_with_expanded_forest_content() {
        let runtime = WorldRuntime::build(WorldDefinition::autumn_stage2());

        assert_eq!(runtime.surface_raster().extent(), 256.0);
        assert_eq!(runtime.surface_raster().content_extent(), 150.0);
        assert_eq!(runtime.surface_raster().resolution(), 1025);
        assert_eq!(runtime.physics_packet().terrain().extent(), 256.0);
    }

    #[test]
    fn build_progress_reports_each_owned_stage() {
        let mut events = Vec::new();
        let _runtime = WorldRuntime::build_with_progress(
            WorldDefinition::autumn_stage1(),
            |stage, fraction| events.push((stage, fraction)),
        );

        assert_eq!(events.first(), Some(&(WorldBuildStage::Surface, 0.0)));
        assert_eq!(events.last(), Some(&(WorldBuildStage::Ring, 1.0)));
        for stage in [
            WorldBuildStage::Surface,
            WorldBuildStage::Layout,
            WorldBuildStage::RenderPacket,
            WorldBuildStage::PhysicsPacket,
            WorldBuildStage::Ring,
        ] {
            assert!(
                events
                    .iter()
                    .any(|(event_stage, fraction)| { *event_stage == stage && *fraction == 0.0 })
            );
            assert!(
                events
                    .iter()
                    .any(|(event_stage, fraction)| { *event_stage == stage && *fraction == 1.0 })
            );
        }
    }

    #[test]
    fn update_rebuilds_rings_only_after_camera_cell_changes() {
        let mut runtime = WorldRuntime::build(WorldDefinition::autumn_stage1());
        let frame = |x| WorldFrame::new(1.0 / 60.0, 1.0, Vec3::new(x, 4.0, 0.0), Vec3::ZERO);

        assert!(runtime.update(frame(5.0)));
        assert!(!runtime.update(frame(5.25)));
        assert!(runtime.update(frame(6.0)));
        assert_eq!(runtime.frame().camera_position.x, 6.0);
    }

    #[test]
    fn combined_floor_ring_keeps_layer_identity_and_counts() {
        let runtime = WorldRuntime::build(WorldDefinition::autumn_stage1());
        let (carpet, undergrowth) = runtime.ring_layer_counts();

        assert!(carpet > 0);
        assert!(undergrowth > 0);
        assert_eq!(carpet + undergrowth, runtime.ground_ring_cells().len());
        assert_eq!(
            carpet,
            runtime
                .ground_ring_cells()
                .iter()
                .filter(|cell| cell.representative[3] == 0.0)
                .count()
        );
        assert_eq!(
            undergrowth,
            runtime
                .ground_ring_cells()
                .iter()
                .filter(|cell| cell.representative[3] == 1.0)
                .count()
        );
    }

    #[test]
    fn representation_lod_follows_camera_without_changing_object_registry() {
        let mut runtime = WorldRuntime::build(WorldDefinition::autumn_stage1());
        let initial_ids: Vec<_> = runtime
            .representation_lod()
            .states()
            .iter()
            .map(|state| state.object_id)
            .collect();
        let frame = |x| WorldFrame::new(1.0 / 60.0, 1.0, Vec3::new(x, 4.0, 0.0), Vec3::ZERO);

        runtime.update(frame(5.0));
        let near_revision = runtime.representation_lod().revision();
        runtime.update(frame(120.0));

        let lod = runtime.representation_lod();
        assert!(lod.revision() > near_revision);
        assert_eq!(
            lod.states()
                .iter()
                .map(|state| state.object_id)
                .collect::<Vec<_>>(),
            initial_ids
        );
        assert!(lod.band_counts()[2] > 0);
        assert!(
            lod.states()
                .iter()
                .all(|state| state.weights.total() <= 1.001)
        );
        assert_eq!(
            runtime.representation_packets().len(),
            runtime.layout().objects().len()
        );
        assert_eq!(
            runtime.representation_packets()[0].object_id.0,
            initial_ids[0]
        );
        assert_eq!(
            runtime.representation_packets()[0].dab_weights,
            lod.states()[0].weights
        );
    }
}
