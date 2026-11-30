//! Autumn world definition and CPU snapshot builder.
//!
//! This adapter owns the current Autumn content generators while returning
//! only engine-owned CPU packets to the shared runtime.

pub(crate) mod flower_dabs;
pub(crate) mod foliage_dabs;
pub(crate) mod path_dabs;
pub(crate) mod tree;
pub(crate) mod tree_dabs;
pub(crate) mod tree_floor_dabs;
pub(crate) mod undergrowth_dabs;

use crate::{
    engine::world::WorldDefinition,
    engine::world::seed::SeedDomain,
    engine::{
        contracts::{
            ColliderKind, ColliderPacket, DabLayerPacket, ObjectId, PhysicsPacket, RenderLayerMask,
            RenderObjectPacket, SurfaceField, SurfaceRenderPacket, VisibilityRange, WorldLayout,
            WorldObject, WorldObjectKind, WorldRenderPacket, WorldTier,
        },
        paint::DabLayerKind,
        runtime::{RepresentationLodPolicy, WorldRuntime},
        world_source::{WorldBuildOutput, WorldBuildStage, WorldSource},
    },
};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AutumnWorldBuilder;

impl AutumnWorldBuilder {
    /// Returns the active Stage 2 definition owned by this world adapter.
    pub(crate) const fn definition() -> WorldDefinition {
        WorldDefinition::autumn_stage2()
    }

    pub(crate) fn build_runtime(
        definition: WorldDefinition,
        progress: impl FnMut(WorldBuildStage, f32),
    ) -> WorldRuntime {
        WorldRuntime::build_from_source(&Self, definition, progress)
    }
}

impl WorldSource for AutumnWorldBuilder {
    fn build(
        &self,
        definition: WorldDefinition,
        progress: &mut dyn FnMut(WorldBuildStage, f32),
    ) -> WorldBuildOutput {
        let surface_field = SurfaceField::from_config(definition.config);
        progress(WorldBuildStage::Surface, 0.0);
        let surface_raster = surface_field
            .rasterize_with_progress(definition.config.surface_resolution, |fraction| {
                progress(WorldBuildStage::Surface, fraction)
            });
        progress(WorldBuildStage::Surface, 1.0);

        progress(WorldBuildStage::Layout, 0.0);
        let instances = tree::population(
            &surface_raster,
            definition.generation().stream(SeedDomain::Forest),
        );
        let tree_layouts = tree::layouts_for(&surface_raster, &instances);
        let objects = instances
            .iter()
            .map(|instance| {
                let tier = if instance.hero {
                    WorldTier::Near
                } else {
                    WorldTier::from_corridor(
                        surface_raster
                            .config()
                            .forest_corridor_distance(instance.ground.x, instance.ground.y),
                    )
                };
                WorldObject {
                    id: ObjectId(instance.id),
                    kind: WorldObjectKind::Tree,
                    content_class: tree_source_class(instance.source),
                    ground: instance.ground,
                    scale: instance.scale,
                    seed: instance.seed,
                    tier,
                    render_layers: RenderLayerMask::for_tier(tier),
                    visibility: VisibilityRange::for_tier(tier),
                    collider: if instance.ground.x.abs() <= definition.config.physics_extent
                        && instance.ground.y.abs() <= definition.config.physics_extent
                    {
                        ColliderKind::Capsule
                    } else {
                        ColliderKind::None
                    },
                    casts_shadow: true,
                }
            })
            .collect();
        let layout = WorldLayout::from_objects(objects);
        progress(WorldBuildStage::Layout, 1.0);

        progress(WorldBuildStage::RenderPacket, 0.0);
        let (tree_dabs, tree_dab_ranges) = tree_dabs::generate_with_ranges(
            layout.objects(),
            &tree_layouts,
            surface_raster.config().dab_density,
        );
        let (tree_vertices, tree_geometry_ranges) =
            tree::vertices_from_layouts_with_ranges(&tree_layouts);
        let objects = layout
            .objects()
            .iter()
            .map(|object| RenderObjectPacket {
                object_id: object.id,
                kind: object.kind,
                tier: object.tier,
                anchor: glam::Vec3::new(
                    object.ground.x,
                    surface_raster.height_at(object.ground),
                    object.ground.y,
                ),
                render_layers: object.render_layers,
                visibility: object.visibility,
                casts_shadow: object.casts_shadow,
            })
            .collect();
        let dab_layers = vec![
            DabLayerPacket::new(DabLayerKind::Tree, tree_dabs),
            DabLayerPacket::new(
                DabLayerKind::TreeFloor,
                tree_floor_dabs::generate(&surface_raster, &layout),
            ),
            DabLayerPacket::new(DabLayerKind::Path, path_dabs::generate(&surface_raster)),
            DabLayerPacket::new(
                DabLayerKind::Foliage,
                foliage_dabs::generate(&surface_raster, &layout),
            ),
            DabLayerPacket::new(
                DabLayerKind::Undergrowth,
                undergrowth_dabs::generate(&surface_raster, &layout),
            ),
            DabLayerPacket::new(
                DabLayerKind::Flowers,
                flower_dabs::generate(&surface_raster, &layout),
            ),
        ];
        let render_packet = WorldRenderPacket::from_parts(
            objects,
            RepresentationLodPolicy::from_haze(surface_raster.config().haze),
            SurfaceRenderPacket::from_surface(&surface_raster),
            tree_vertices,
            tree_geometry_ranges,
            tree_dab_ranges,
            dab_layers,
        );
        progress(WorldBuildStage::RenderPacket, 1.0);

        progress(WorldBuildStage::PhysicsPacket, 0.0);
        let colliders = layout
            .objects()
            .iter()
            .zip(&tree_layouts)
            .filter(|(object, _)| object.collider == ColliderKind::Capsule)
            .map(|(object, tree_layout)| {
                let trunk = &tree_layout.branches[0];
                let trunk_start = trunk.points[0];
                let trunk_end = *trunk.points.last().expect("tree trunk has a top point");
                ColliderPacket {
                    object_id: object.id,
                    center: trunk_start.lerp(trunk_end, 0.5),
                    half_height: (trunk_end.y - trunk_start.y).abs() * 0.5,
                    radius: trunk.radii[0] * 1.2,
                }
            })
            .collect();
        let physics_packet = PhysicsPacket::from_parts(surface_raster.clone(), colliders);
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

fn tree_source_class(source: tree::TreeSource) -> u32 {
    match source {
        tree::TreeSource::Stage1Authored => 0,
        tree::TreeSource::ForestPopulation => 1,
        tree::TreeSource::Landmark => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::{AutumnWorldBuilder, WorldSource};
    use crate::engine::contracts::ColliderKind;
    use crate::engine::world::WorldDefinition;

    #[test]
    fn stage2_assigns_tree_colliders_inside_playable_bounds() {
        let definition = WorldDefinition::autumn_stage2();
        let mut progress = |_, _| {};
        let output = AutumnWorldBuilder.build(definition, &mut progress);
        let extent = definition.config.physics_extent;
        let playable_trees = output
            .layout
            .objects()
            .iter()
            .filter(|object| object.ground.x.abs() <= extent && object.ground.y.abs() <= extent)
            .count();

        assert!(playable_trees > 3);
        assert_eq!(output.physics_packet.tree_colliders().len(), playable_trees);
        assert!(
            output
                .layout
                .objects()
                .iter()
                .any(|object| object.tier != super::WorldTier::Near
                    && object.collider == ColliderKind::Capsule)
        );
    }
}
