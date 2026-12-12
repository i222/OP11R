//! Autumn world definition and CPU snapshot builder.
//!
//! This adapter owns the current Autumn content generators while returning
//! only engine-owned CPU packets to the shared runtime.

pub(crate) mod flower_dabs;
pub(crate) mod foliage_dabs;
pub(crate) mod forest;
pub(crate) mod forest_dabs;
pub(crate) mod forest_grow;
#[cfg(test)]
mod golden;
pub(crate) mod litter_palette;
pub(crate) mod path_dabs;
pub(crate) mod rng;
pub(crate) mod sky_dabs;
pub(crate) mod tree;
pub(crate) mod tree_dabs;
pub(crate) mod tree_floor_dabs;
pub(crate) mod undergrowth_dabs;

use glam::{Vec2, Vec3};

use crate::{
    engine::world::WorldDefinition,
    engine::world::config::{PathProfile, WorldConfig},
    engine::{
        contracts::{
            ColliderKind, ColliderPacket, DabLayerPacket, ObjectId, PhysicsPacket, QualityPreset,
            RenderLayerMask, RenderObjectPacket, ShadowCameraConfig, ShadowConfig,
            ShadowProxyInstance, SurfaceField, SurfaceRaster, SurfaceRenderPacket, VisibilityRange,
            WorldGeometryPacket, WorldLayout, WorldObject, WorldObjectKind, WorldRenderPacket,
            WorldTier,
        },
        paint::{Dab, DabLayerKind},
        runtime::{RepresentationLodPolicy, RingGridSpec, WorldRuntime},
        world_source::{WorldBuildOutput, WorldBuildStage, WorldSource},
    },
};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AutumnWorldBuilder;

/// Reference shadow resolutions and projections from `src/oilpaint/shade.js`.
const LOW_WORLD_SHADOW_DIMENSIONS: [u32; 2] = [2048, 1280];
const WORLD_SHADOW_DIMENSIONS: [u32; 2] = [4096, 2560];
const FIGURE_SHADOW_DIMENSIONS: [u32; 2] = [256, 256];
const WORLD_SHADOW_CENTER: [f32; 3] = [0.0, 11.0, -8.0];
const WORLD_SHADOW_HALF_EXTENT: [f32; 2] = [165.0, 104.0];
const WORLD_SHADOW_LIGHT_DISTANCE: f32 = 400.0;
const WORLD_SHADOW_NEAR: f32 = 10.0;
const WORLD_SHADOW_FAR: f32 = 800.0;
const FIGURE_SHADOW_HALF_EXTENT: f32 = 3.2;
const FIGURE_SHADOW_LIGHT_DISTANCE: f32 = 30.0;
const FIGURE_SHADOW_NEAR: f32 = 1.0;
const FIGURE_SHADOW_FAR: f32 = 60.0;
const SHADOW_DEPTH_BIAS: f32 = 0.0009;
const FIGURE_SHADOW_FILTER_RADIUS_TEXELS: f32 = 1.5;

impl AutumnWorldBuilder {
    /// Returns the active Stage 2 definition owned by this world adapter.
    pub(crate) const fn definition() -> WorldDefinition {
        WorldDefinition::autumn_stage2()
    }

    /// The low autumn sun the reference lights the trees and the wanderer with (`SUN` in
    /// `src/oilpaint/common.js`), as the unit direction towards it. The renderer and the
    /// character read it from here, so the world owns its light.
    pub(crate) fn sun() -> Vec3 {
        Vec3::new(-0.44, 0.5, -0.75).normalize()
    }

    /// Reference M5 shadow budgets and light-camera settings for this world.
    pub(crate) fn shadow_config(quality: QualityPreset) -> ShadowConfig {
        let world_map_size = match quality {
            QualityPreset::Low => LOW_WORLD_SHADOW_DIMENSIONS,
            QualityPreset::Balanced | QualityPreset::High => WORLD_SHADOW_DIMENSIONS,
        };
        ShadowConfig {
            world_map_size,
            world_center: Vec3::from_array(WORLD_SHADOW_CENTER),
            world_camera: ShadowCameraConfig {
                half_extent: Vec2::from_array(WORLD_SHADOW_HALF_EXTENT),
                light_distance: WORLD_SHADOW_LIGHT_DISTANCE,
                near: WORLD_SHADOW_NEAR,
                far: WORLD_SHADOW_FAR,
            },
            figure_map_size: FIGURE_SHADOW_DIMENSIONS,
            figure_camera: ShadowCameraConfig {
                half_extent: Vec2::splat(FIGURE_SHADOW_HALF_EXTENT),
                light_distance: FIGURE_SHADOW_LIGHT_DISTANCE,
                near: FIGURE_SHADOW_NEAR,
                far: FIGURE_SHADOW_FAR,
            },
            depth_bias: SHADOW_DEPTH_BIAS,
            figure_filter_radius_texels: FIGURE_SHADOW_FILTER_RADIUS_TEXELS,
        }
    }

    /// Reference carpet grid (`floor.js` / `ground.js`), kept at the world
    /// boundary so the shared renderer only sees an engine-owned policy.
    pub(crate) fn carpet_ring_spec() -> RingGridSpec {
        RingGridSpec::new(
            192,
            3,
            0.14,
            6,
            Vec2::new(5.0, 9.0),
            Vec2::splat(4000.0),
            [0.0, 8.0],
            true,
        )
    }

    /// Reference bracken/fern/grass ring (`growth` in `floor.js`).
    pub(crate) fn growth_ring_spec() -> RingGridSpec {
        RingGridSpec::new(
            96,
            6,
            0.42,
            4,
            Vec2::new(2.5, 12.0),
            Vec2::new(60.0, 420.0),
            [0.0, 4.0],
            false,
        )
    }

    pub(crate) fn build_runtime(
        definition: WorldDefinition,
        progress: impl FnMut(WorldBuildStage, f32),
    ) -> WorldRuntime {
        WorldRuntime::build_from_source(&Self, definition, progress)
    }
}

/// The trees of a world, ready for the layout, the render packet and the physics packet.
struct Wood {
    objects: Vec<WorldObject>,
    /// Trunks and limbs, one layout per object.
    layouts: Vec<tree::TreeLayout>,
    /// The tree layer: the bark marks of the reference wood, or the stems and cluster dabs of the
    /// authored trees.
    tree_dabs: Vec<Dab>,
    tree_dab_ranges: Vec<tree_dabs::TreeDabRange>,
    /// Leaves for the foliage layer, ahead of the ground foliage.
    leaf_dabs: Vec<Dab>,
    /// Broad crown proxies drawn only into the world shadow map.
    shadow_proxies: Vec<ShadowProxyInstance>,
    colliders: Vec<ColliderPacket>,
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
        let sun = Self::sun();
        let wood = match definition.config.path_profile {
            PathProfile::LegacySinusoid => legacy_wood(&surface_raster, definition),
            PathProfile::ReferenceSpline => reference_wood(&surface_raster, definition.config, sun),
        };
        let layout = WorldLayout::from_objects(wood.objects);
        progress(WorldBuildStage::Layout, 1.0);

        progress(WorldBuildStage::RenderPacket, 0.0);
        let (tree_vertices, tree_geometry_ranges) =
            tree::vertices_from_layouts_with_ranges(&wood.layouts);
        let objects = layout
            .objects()
            .iter()
            .map(|object| RenderObjectPacket {
                object_id: object.id,
                kind: object.kind,
                tier: object.tier,
                anchor: Vec3::new(
                    object.ground.x,
                    surface_raster
                        .clamped_height_at(f64::from(object.ground.x), f64::from(object.ground.y))
                        as f32,
                    object.ground.y,
                ),
                render_layers: object.render_layers,
                visibility: object.visibility,
                casts_shadow: object.casts_shadow,
            })
            .collect();
        let mut foliage = wood.leaf_dabs;
        foliage.extend(foliage_dabs::generate(&surface_raster, &layout, sun));
        let dab_layers = vec![
            DabLayerPacket::new(DabLayerKind::Tree, wood.tree_dabs),
            DabLayerPacket::new(
                DabLayerKind::TreeFloor,
                tree_floor_dabs::generate(&surface_raster, &layout, sun),
            ),
            DabLayerPacket::new(DabLayerKind::Path, path_dabs::generate(&surface_raster)),
            DabLayerPacket::new(DabLayerKind::Foliage, foliage),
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
            WorldGeometryPacket::new(tree_vertices, tree_geometry_ranges, wood.shadow_proxies),
            wood.tree_dab_ranges,
            dab_layers,
        );
        progress(WorldBuildStage::RenderPacket, 1.0);

        progress(WorldBuildStage::PhysicsPacket, 0.0);
        let physics_packet = PhysicsPacket::from_parts(surface_raster.clone(), wood.colliders);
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

/// The authored Stage 1 trees, with approximated crowns and the legacy cluster dabs.
/// Used by the `LegacySinusoid` profile.
fn legacy_wood(surface: &SurfaceRaster, definition: WorldDefinition) -> Wood {
    let instances = tree::authored_trees();
    let layouts = tree::layouts_for(surface, &instances);
    let objects: Vec<WorldObject> = instances
        .iter()
        .map(|instance| {
            let tier = if instance.hero {
                WorldTier::Near
            } else {
                WorldTier::from_corridor(
                    surface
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
                collider: tree_collider_kind(tier, instance.ground, definition.config),
                casts_shadow: true,
            }
        })
        .collect();
    let (tree_dabs, tree_dab_ranges) =
        tree_dabs::generate_with_ranges(&objects, &layouts, surface.config().dab_density);
    let colliders = objects
        .iter()
        .zip(&layouts)
        .filter(|(object, _)| object.collider == ColliderKind::Cylinder)
        .map(|(object, layout)| {
            let trunk = &layout.branches[0];
            let base = trunk.points[0];
            ColliderPacket {
                object_id: object.id,
                center: Vec3::new(base.x, base.y + TREE_COLLIDER_CENTRE_HEIGHT, base.z),
                half_height: TREE_COLLIDER_HALF_HEIGHT,
                radius: trunk.radii[0] * TREE_COLLIDER_RADIUS_SCALE,
            }
        })
        .collect();

    Wood {
        objects,
        layouts,
        tree_dabs,
        tree_dab_ranges,
        leaf_dabs: Vec::new(),
        shadow_proxies: Vec::new(),
        colliders,
    }
}

/// The reference wood (`src/world/forest.js`): planted, grown and painted in the reference's own order.
/// Used by the `ReferenceSpline` profile.
fn reference_wood(surface: &SurfaceRaster, config: WorldConfig, sun: Vec3) -> Wood {
    let ground = |x: f64, z: f64| surface.clamped_height_at(x, z);
    let planted = forest::thin(forest::plant(config, ground), config.forest_density);
    let grown = forest_grow::grow(config, &planted, ground);
    // `src/world/forest.js` adds detail-1 icospheres at 0.36× lobe radius to
    // its static shade scene; the renderer supplies the shared sphere mesh.
    let shadow_proxies = grown
        .shadow_lobes
        .iter()
        .map(shadow_proxy_from_lobe)
        .collect();
    let ids: Vec<ObjectId> = (0..planted.len())
        .map(|index| ObjectId(index as u32))
        .collect();
    let dabs = forest_dabs::generate(&grown, &ids, config.dab_density, sun);

    let first_landmark = planted.len() - forest::LANDMARK_TREES;
    let objects: Vec<WorldObject> = planted
        .iter()
        .enumerate()
        .map(|(index, tree)| {
            let ground_xz = Vec2::new(tree.x as f32, tree.z as f32);
            WorldObject {
                id: ObjectId(index as u32),
                kind: WorldObjectKind::Tree,
                content_class: tree_source_class(if index >= first_landmark {
                    tree::TreeSource::Landmark
                } else {
                    tree::TreeSource::ForestPopulation
                }),
                ground: ground_xz,
                scale: 1.0,
                seed: tree.seed as u32,
                tier: tree.tier,
                render_layers: RenderLayerMask::for_tier(tree.tier),
                visibility: VisibilityRange::for_tier(tree.tier),
                collider: tree_collider_kind(tree.tier, ground_xz, config),
                casts_shadow: true,
            }
        })
        .collect();
    // The reference's colliders: full trees within the collider way distance, at 1.15 × their radius.
    let colliders = objects
        .iter()
        .zip(&planted)
        .filter(|(object, _)| object.collider == ColliderKind::Cylinder)
        .map(|(object, tree)| ColliderPacket {
            object_id: object.id,
            center: Vec3::new(
                tree.x as f32,
                tree.y as f32 + TREE_COLLIDER_CENTRE_HEIGHT,
                tree.z as f32,
            ),
            half_height: TREE_COLLIDER_HALF_HEIGHT,
            radius: tree.radius as f32 * TREE_COLLIDER_RADIUS_SCALE,
        })
        .collect();

    Wood {
        objects,
        layouts: grown.trees,
        tree_dabs: dabs.bark,
        tree_dab_ranges: dabs.bark_ranges,
        leaf_dabs: dabs.leaves,
        shadow_proxies,
        colliders,
    }
}

fn shadow_proxy_from_lobe(lobe: &forest_grow::ShadowLobe) -> ShadowProxyInstance {
    let radius = (lobe.radius * 0.36) as f32;
    ShadowProxyInstance {
        center: lobe.center.as_vec3(),
        radii: Vec3::new(radius, radius * 0.8, radius),
    }
}

/// Reference collider policy (`src/world/forest.js`): only near trees within
/// 60 m of the way block the wanderer. Everything else is walk-through.
const COLLIDER_WAY_DISTANCE: f32 = 60.0;
/// Reference tree colliders (`src/world/forest.js`, `src/main.js`): radius
/// `1.15 · r`, half-height 5 m, centred 4.5 m above the ground.
const TREE_COLLIDER_RADIUS_SCALE: f32 = 1.15;
const TREE_COLLIDER_HALF_HEIGHT: f32 = 5.0;
const TREE_COLLIDER_CENTRE_HEIGHT: f32 = 4.5;

fn tree_collider_kind(tier: WorldTier, ground: Vec2, config: WorldConfig) -> ColliderKind {
    let inside_playable =
        ground.x.abs() <= config.physics_extent && ground.y.abs() <= config.physics_extent;
    // The reference measures the way everywhere for trees, not only near the start.
    let near_the_way = config.forest_way_distance(f64::from(ground.x), f64::from(ground.y))
        < f64::from(COLLIDER_WAY_DISTANCE);
    if tier == WorldTier::Near && inside_playable && near_the_way {
        ColliderKind::Cylinder
    } else {
        ColliderKind::None
    }
}

fn tree_source_class(source: tree::TreeSource) -> u32 {
    match source {
        tree::TreeSource::Stage1Authored => 0,
        tree::TreeSource::ForestPopulation => 1,
        tree::TreeSource::Landmark => 2,
    }
}

/// The reference ground for the tests that need it: the raster of the Autumn
/// world, built once, so that `heightAt` reads the same map as the build.
#[cfg(test)]
pub(crate) fn reference_raster() -> &'static SurfaceRaster {
    static RASTER: std::sync::OnceLock<SurfaceRaster> = std::sync::OnceLock::new();
    RASTER.get_or_init(|| {
        let config = WorldDefinition::autumn_stage2().config;
        SurfaceField::from_config(config).rasterize(config.surface_resolution)
    })
}

#[cfg(test)]
mod tests {
    use super::{
        AutumnWorldBuilder, COLLIDER_WAY_DISTANCE, DabLayerKind, WorldSource, WorldTier,
        forest_grow, shadow_proxy_from_lobe, sky_dabs, tree,
    };
    use crate::engine::contracts::{ColliderKind, QualityPreset};
    use crate::engine::world::WorldDefinition;
    use glam::{DVec3, Vec2, Vec3};

    #[test]
    fn shadow_proxies_match_the_reference_lobe_scale() {
        let proxy = shadow_proxy_from_lobe(&forest_grow::ShadowLobe {
            center: DVec3::new(1.0, 2.0, 3.0),
            radius: 10.0,
        });

        assert_eq!(proxy.center, Vec3::new(1.0, 2.0, 3.0));
        assert!(
            (proxy.radii - Vec3::new(3.6, 2.88, 3.6))
                .abs()
                .max_element()
                < 1e-6,
            "reference lobe radii must be scaled by 0.36, with vertical squash 0.8"
        );
    }

    #[test]
    fn the_autumn_sun_is_the_reference_low_sun_as_a_unit_vector() {
        let sun = AutumnWorldBuilder::sun();
        assert_eq!(sun, Vec3::new(-0.44, 0.5, -0.75).normalize());
        assert!((sun.length() - 1.0).abs() < 1e-6);
        assert!(sun.y > 0.0, "the sun stands above the wood");
    }

    #[test]
    fn shadow_config_uses_reference_projections_and_quality_resolution() {
        let low = AutumnWorldBuilder::shadow_config(QualityPreset::Low);
        let balanced = AutumnWorldBuilder::shadow_config(QualityPreset::Balanced);
        let high = AutumnWorldBuilder::shadow_config(QualityPreset::High);

        assert_eq!(low.world_map_size, [2048, 1280]);
        assert_eq!(balanced.world_map_size, [4096, 2560]);
        assert_eq!(high.world_map_size, [4096, 2560]);
        assert_eq!(balanced.world_center, Vec3::new(0.0, 11.0, -8.0));
        assert_eq!(balanced.world_camera.half_extent, Vec2::new(165.0, 104.0));
        assert_eq!(balanced.world_camera.light_distance, 400.0);
        assert_eq!(balanced.world_camera.near, 10.0);
        assert_eq!(balanced.world_camera.far, 800.0);
        assert_eq!(balanced.figure_map_size, [256, 256]);
        assert_eq!(balanced.figure_camera.half_extent, Vec2::splat(3.2));
        assert_eq!(balanced.figure_camera.light_distance, 30.0);
        assert_eq!(balanced.figure_camera.near, 1.0);
        assert_eq!(balanced.figure_camera.far, 60.0);
        assert_eq!(balanced.depth_bias, 0.0009);
        assert_eq!(balanced.figure_filter_radius_texels, 1.5);
    }

    #[test]
    fn carpet_ring_uses_the_reference_grid_and_instance_budget() {
        let spec = AutumnWorldBuilder::carpet_ring_spec();
        assert_eq!(spec.cells_per_side, 192);
        assert_eq!(spec.dabs_per_cell, 3);
        assert_eq!(spec.finest_cell_size, 0.14);
        assert_eq!(spec.levels, 6);
        assert_eq!(spec.min_pixels, Vec2::new(5.0, 9.0));
        assert_eq!(spec.max_pixels, Vec2::splat(4000.0));
        assert_eq!(spec.brush_cells, [0.0, 8.0]);
        assert!(spec.independent_dabs);
        assert_eq!(spec.instances_per_level(), 110_592);
        assert_eq!(spec.total_instance_slots(), 663_552);
        assert!((spec.near_distance() - 6.1824).abs() < 1e-5);
    }

    #[test]
    fn growth_ring_uses_the_reference_grid_and_instance_budget() {
        let spec = AutumnWorldBuilder::growth_ring_spec();
        assert_eq!(spec.cells_per_side, 96);
        assert_eq!(spec.dabs_per_cell, 6);
        assert_eq!(spec.finest_cell_size, 0.42);
        assert_eq!(spec.levels, 4);
        assert_eq!(spec.min_pixels, Vec2::new(2.5, 12.0));
        assert_eq!(spec.max_pixels, Vec2::new(60.0, 420.0));
        assert_eq!(spec.brush_cells, [0.0, 4.0]);
        assert!(!spec.independent_dabs);
        assert_eq!(spec.instances_per_level(), 55_296);
        assert_eq!(spec.total_instance_slots(), 221_184);
        assert!((spec.near_distance() - 9.2736).abs() < 1e-5);
    }

    #[test]
    fn tree_colliders_follow_the_reference_policy() {
        let definition = WorldDefinition::autumn_stage2();
        let mut progress = |_, _| {};
        let output = AutumnWorldBuilder.build(definition, &mut progress);
        let config = definition.config;

        let cylinders = output
            .layout
            .objects()
            .iter()
            .filter(|object| object.collider == ColliderKind::Cylinder)
            .count();
        assert!(
            cylinders > 3,
            "too few near trees beside the way: {cylinders}"
        );
        assert_eq!(output.physics_packet.tree_colliders().len(), cylinders);

        for object in output.layout.objects() {
            if object.collider == ColliderKind::Cylinder {
                assert_eq!(object.tier, WorldTier::Near);
                assert!(
                    config.forest_way_distance(
                        f64::from(object.ground.x),
                        f64::from(object.ground.y)
                    ) < f64::from(COLLIDER_WAY_DISTANCE)
                );
            }
        }
        assert!(
            output
                .layout
                .objects()
                .iter()
                .any(|object| object.tier != WorldTier::Near
                    && object.collider == ColliderKind::None),
            "far trees must stay walk-through"
        );
    }

    #[test]
    fn high_quality_layers_stay_within_five_percent_of_budget() {
        let definition = WorldDefinition::autumn_stage2().with_quality(QualityPreset::High);
        let mut progress = |_, _| {};
        let output = AutumnWorldBuilder.build(definition, &mut progress);

        assert_eq!(
            output.layout.objects().len(),
            crate::worlds::autumn::golden::TREE_COUNT
        );
        for (tier, expected) in WorldTier::ALL
            .into_iter()
            .zip(crate::worlds::autumn::golden::TIER_COUNTS)
        {
            let actual = output
                .layout
                .objects()
                .iter()
                .filter(|object| object.tier == tier)
                .count();
            assert_eq!(actual, expected, "{tier:?} tree count");
        }

        let render = output.render_packet;
        assert!(
            !render.shadow_proxies().is_empty(),
            "reference crown lobes must reach the world shadow packet"
        );
        assert!(render.shadow_proxies().iter().all(|proxy| {
            proxy.center.is_finite() && proxy.radii.is_finite() && proxy.radii.min_element() > 0.0
        }));
        assert_eq!(
            render.tree_dab_ranges().len(),
            output.layout.objects().len()
        );
        assert_eq!(
            render.tree_geometry_ranges().len(),
            output.layout.objects().len()
        );

        // Bark and forest leaves are golden totals. The other layers are this
        // crate's own budgets at floor_density 0.72: they guard against drift,
        // not against the reference. The Foliage packet also contains 33,372
        // existing ground-foliage dabs.
        let layer_budgets = [
            (DabLayerKind::Terrain, 0),
            (
                DabLayerKind::Tree,
                crate::worlds::autumn::golden::BARK_TOTAL,
            ),
            (DabLayerKind::TreeFloor, 151_212),
            (DabLayerKind::Path, 4_200),
            (
                DabLayerKind::Foliage,
                crate::worlds::autumn::golden::LEAF_TOTAL + 33_372,
            ),
            (DabLayerKind::Undergrowth, 12_960),
            (DabLayerKind::Flowers, 691),
            (DabLayerKind::Compatibility, 0),
        ];
        for (kind, expected) in layer_budgets {
            let actual = render
                .dab_layers()
                .iter()
                .filter(|layer| layer.kind() == kind)
                .map(|layer| layer.dabs().len())
                .sum::<usize>();
            assert_within_five_percent(&format!("{kind:?} dabs"), actual, expected);
        }

        assert_within_five_percent(
            "carpet GPU slots",
            usize::try_from(AutumnWorldBuilder::carpet_ring_spec().total_instance_slots())
                .expect("the reference carpet slot budget fits usize"),
            663_552,
        );
        assert_within_five_percent(
            "growth GPU slots",
            usize::try_from(AutumnWorldBuilder::growth_ring_spec().total_instance_slots())
                .expect("the reference growth slot budget fits usize"),
            221_184,
        );
        assert_within_five_percent(
            "sky strokes",
            sky_dabs::generate().len(),
            sky_dabs::REFERENCE_STROKE_COUNT,
        );
    }

    fn assert_within_five_percent(label: &str, actual: usize, expected: usize) {
        let tolerance = expected as f64 * 0.05;
        let difference = actual.abs_diff(expected) as f64;
        assert!(
            difference <= tolerance,
            "{label}: actual={actual}, expected={expected}, tolerance=±{tolerance:.1}"
        );
    }

    #[test]
    fn reference_trunks_have_the_reference_rings_and_bury_their_base() {
        let (planted, grown) = forest_grow::reference_wood();
        assert_eq!(planted.len(), grown.trees.len());
        for (tree, layout) in planted.iter().zip(&grown.trees) {
            let rings = match tree.tier {
                WorldTier::Near => 9,
                WorldTier::Middle => 5,
                WorldTier::Far => 3,
            };
            let trunk = &layout.branches[0];
            assert_eq!(
                trunk.points.len(),
                rings,
                "tree at ({}, {})",
                tree.x,
                tree.z
            );
            let base = trunk.points[0];
            assert!(
                (f64::from(base.y) - (tree.y - 0.3)).abs() < 1e-4,
                "the trunk enters the ground 0.30 m below the map: {} vs {}",
                base.y,
                tree.y - 0.3
            );
        }
    }

    #[test]
    fn reference_trunk_meshes_keep_the_reference_sides_and_normals() {
        let (planted, grown) = forest_grow::reference_wood();
        let far = planted
            .iter()
            .position(|tree| tree.tier == WorldTier::Far)
            .expect("the reference wood has far trees");
        let (_, far_ranges) = tree::vertices_from_layouts_with_ranges(&grown.trees[far..far + 1]);
        assert_eq!(
            far_ranges[0].count,
            (3 - 1) * 5 * 6,
            "far trunks are 3 rings of 5 sides, two triangles per quad; foliage is dab-owned"
        );

        let (vertices, _) = tree::vertices_from_layouts_with_ranges(&grown.trees);
        assert!(
            vertices
                .iter()
                .any(|vertex| (vertex.normal[0].abs() + vertex.normal[2].abs()) > 0.01),
            "trunk faces need horizontal normals for the bark underpainting"
        );
    }

    #[test]
    fn birch_trunk_mesh_is_pale_while_other_species_keep_brown_bark() {
        let (planted, grown) = forest_grow::reference_wood();
        let birch = planted
            .iter()
            .position(|tree| tree.species == tree::TreeSpecies::Birch)
            .expect("the reference wood has birch stands");
        let beech = planted
            .iter()
            .position(|tree| tree.species == tree::TreeSpecies::Beech)
            .expect("the reference wood has beeches");

        let (birch_vertices, _) =
            tree::vertices_from_layouts_with_ranges(&grown.trees[birch..=birch]);
        assert!(!birch_vertices.is_empty());
        assert!(
            birch_vertices
                .iter()
                .all(|vertex| vertex.color.iter().all(|channel| *channel > 0.6)),
            "birch trunk mesh must be paper-pale, got {:?}",
            birch_vertices.first().map(|vertex| vertex.color)
        );

        let (beech_vertices, _) =
            tree::vertices_from_layouts_with_ranges(&grown.trees[beech..=beech]);
        assert!(!beech_vertices.is_empty());
        assert!(
            beech_vertices
                .iter()
                .all(|vertex| vertex.color[0] > vertex.color[2] && vertex.color[0] < 0.6),
            "beech trunk mesh keeps the brown palette, got {:?}",
            beech_vertices.first().map(|vertex| vertex.color)
        );
    }
}
