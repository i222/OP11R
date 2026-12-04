//! CPU-only world build contracts shared by engine runtime and world modules.

use crate::{
    engine::contracts::{
        layout::WorldLayout,
        packets::{PhysicsPacket, WorldRenderPacket},
        surface::{SurfaceField, SurfaceRaster},
    },
    engine::world::WorldDefinition,
};

/// Coarse progress stages emitted while a deterministic world snapshot is built.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WorldBuildStage {
    Surface,
    Layout,
    RenderPacket,
    PhysicsPacket,
    Ring,
}

impl WorldBuildStage {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Surface => "surface",
            Self::Layout => "layout",
            Self::RenderPacket => "render-packet",
            Self::PhysicsPacket => "physics-packet",
            Self::Ring => "ring",
        }
    }
}

/// CPU-owned immutable data handed from a scene builder to `WorldRuntime`.
///
/// The output contains no `wgpu` resources and no Rapier state. World modules
/// own generation policy; the engine owns the runtime update policy.
pub(crate) struct WorldBuildOutput {
    pub(crate) definition: WorldDefinition,
    pub(crate) surface_field: SurfaceField,
    pub(crate) surface_raster: SurfaceRaster,
    pub(crate) layout: WorldLayout,
    pub(crate) render_packet: WorldRenderPacket,
    pub(crate) physics_packet: PhysicsPacket,
}

/// Scene-independent source of deterministic CPU world snapshots.
pub(crate) trait WorldSource {
    fn build(
        &self,
        definition: WorldDefinition,
        progress: &mut dyn FnMut(WorldBuildStage, f32),
    ) -> WorldBuildOutput;
}

#[cfg(test)]
mod tests {
    use glam::{Vec2, Vec3};

    use super::{WorldBuildOutput, WorldBuildStage, WorldSource};
    use crate::{
        engine::contracts::layout::WorldLayout,
        engine::contracts::surface::SurfaceField,
        engine::runtime::representation_lod::RepresentationLodPolicy,
        engine::world::config::WORLD_CONFIG,
        engine::world::seed::WorldSeed,
        engine::world::{SceneId, WorldDefinition, WorldFrame},
        engine::{
            contracts::{
                PhysicsPacket, SurfaceRenderPacket, WorldGeometryPacket, WorldRenderPacket,
            },
            runtime::WorldRuntime,
        },
    };

    #[derive(Clone, Copy, Debug, Default)]
    struct SyntheticWorldSource;

    impl WorldSource for SyntheticWorldSource {
        fn build(
            &self,
            definition: WorldDefinition,
            progress: &mut dyn FnMut(WorldBuildStage, f32),
        ) -> WorldBuildOutput {
            progress(WorldBuildStage::Surface, 0.0);
            let surface_field = SurfaceField::from_config(definition.config);
            let surface_raster = surface_field.rasterize(17);
            progress(WorldBuildStage::Surface, 1.0);
            progress(WorldBuildStage::Layout, 0.0);
            let layout = WorldLayout::empty();
            progress(WorldBuildStage::Layout, 1.0);

            let render_packet = WorldRenderPacket::from_parts(
                Vec::new(),
                RepresentationLodPolicy::default(),
                SurfaceRenderPacket::from_surface(&surface_raster),
                WorldGeometryPacket::default(),
                Vec::new(),
                Vec::new(),
            );
            let physics_packet = PhysicsPacket::from_parts(surface_raster.clone(), Vec::new());
            progress(WorldBuildStage::RenderPacket, 1.0);
            progress(WorldBuildStage::PhysicsPacket, 1.0);

            WorldBuildOutput {
                definition,
                surface_field,
                surface_raster,
                layout,
                render_packet,
                physics_packet,
            }
        }
    }

    #[test]
    fn synthetic_source_exercises_runtime_without_a_scene_builder() {
        let definition = WorldDefinition {
            scene: SceneId::Aurora,
            seed: WorldSeed::new(7),
            generation_version: 9,
            config: WORLD_CONFIG,
        };
        let mut stages = Vec::new();
        let mut runtime = WorldRuntime::build_from_source(
            &SyntheticWorldSource,
            definition,
            |stage, fraction| stages.push((stage, fraction)),
        );

        assert!(stages.contains(&(WorldBuildStage::Surface, 0.0)));
        assert!(stages.contains(&(WorldBuildStage::Layout, 1.0)));
        assert!(runtime.layout().objects().is_empty());
        assert!(runtime.render_packet().objects().is_empty());
        assert!(runtime.physics_packet().tree_colliders().is_empty());

        runtime.update(WorldFrame::new(
            1.0 / 60.0,
            1.0,
            Vec3::new(2.0, 4.0, 3.0),
            Vec3::new(2.0, 0.0, 3.0),
        ));
        assert_eq!(runtime.frame().camera_position, Vec3::new(2.0, 4.0, 3.0));
        assert_eq!(runtime.surface_raster().sample(Vec2::ZERO).position.x, 0.0);
        assert_eq!(runtime.definition().scene, SceneId::Aurora);
    }
}
