//! CPU-owned render and physics packets shared by world builders.
//!
//! Packets contain no GPU or Rapier resources. They preserve stable object
//! identity and world-space ranges across renderer and physics adapters.

use glam::Vec3;

use crate::{
    engine::contracts::grid::GridVertex,
    engine::contracts::{
        layout::{ObjectId, RenderLayerMask, VisibilityRange, WorldObjectKind, WorldTier},
        surface::SurfaceRaster,
    },
    engine::{
        paint::{Dab, DabLayerKind},
        runtime::representation_lod::{
            RepresentationBand, RepresentationLodPolicy, RepresentationLodState,
            RepresentationObject, RepresentationWeights,
        },
    },
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct GeometryRange {
    pub start: usize,
    pub count: usize,
}

/// An ellipsoid proxy submitted only to the world's shadow-depth pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowProxyInstance {
    pub center: Vec3,
    pub radii: Vec3,
}

/// Geometry buffers and their shadow-only companions for one world snapshot.
#[derive(Default)]
pub(crate) struct WorldGeometryPacket {
    vertices: Vec<GridVertex>,
    ranges: Vec<GeometryRange>,
    shadow_proxies: Vec<ShadowProxyInstance>,
}

impl WorldGeometryPacket {
    pub(crate) fn new(
        vertices: Vec<GridVertex>,
        ranges: Vec<GeometryRange>,
        shadow_proxies: Vec<ShadowProxyInstance>,
    ) -> Self {
        Self {
            vertices,
            ranges,
            shadow_proxies,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DabRange {
    pub object_id: ObjectId,
    pub start: usize,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderObjectPacket {
    pub object_id: ObjectId,
    pub kind: WorldObjectKind,
    pub tier: WorldTier,
    pub anchor: Vec3,
    pub render_layers: RenderLayerMask,
    pub visibility: VisibilityRange,
    pub casts_shadow: bool,
}

/// Dynamic camera-driven representation state shared by geometry, dab and
/// shadow adapters for one object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepresentationRenderPacket {
    pub object_id: ObjectId,
    pub dominant_band: RepresentationBand,
    pub geometry_weights: RepresentationWeights,
    pub dab_weights: RepresentationWeights,
    pub shadow_weights: RepresentationWeights,
    pub render_layers: RenderLayerMask,
    pub casts_shadow: bool,
}

impl RenderObjectPacket {
    pub fn representation_packet(
        self,
        state: RepresentationLodState,
    ) -> RepresentationRenderPacket {
        debug_assert_eq!(self.object_id.0, state.object_id);
        RepresentationRenderPacket {
            object_id: self.object_id,
            dominant_band: state.band,
            geometry_weights: state.weights,
            dab_weights: state.weights,
            shadow_weights: state.weights,
            render_layers: self.render_layers,
            casts_shadow: self.casts_shadow,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SurfaceRenderPacket {
    extent: f32,
    content_extent: f32,
    resolution: u32,
    classification_rgba: Vec<[u8; 4]>,
}

impl SurfaceRenderPacket {
    pub(crate) fn from_surface(surface: &SurfaceRaster) -> Self {
        Self {
            extent: surface.extent(),
            content_extent: surface.content_extent(),
            resolution: surface.resolution(),
            classification_rgba: surface.classification_rgba().to_vec(),
        }
    }

    pub fn extent(&self) -> f32 {
        self.extent
    }

    pub fn content_extent(&self) -> f32 {
        self.content_extent
    }

    pub fn resolution(&self) -> u32 {
        self.resolution
    }

    pub fn classification_rgba(&self) -> &[[u8; 4]] {
        &self.classification_rgba
    }
}

pub struct DabLayerPacket {
    kind: DabLayerKind,
    dabs: Vec<Dab>,
}

impl DabLayerPacket {
    pub(crate) fn new(kind: DabLayerKind, dabs: Vec<Dab>) -> Self {
        Self { kind, dabs }
    }

    pub fn kind(&self) -> DabLayerKind {
        self.kind
    }

    pub fn dabs(&self) -> &[Dab] {
        &self.dabs
    }
}

/// Render-ready data derived from one immutable `WorldLayout`.
///
/// The packet is intentionally CPU-side. GPU renderers own their buffers and
/// can upload the packet without regenerating world geometry or dab placement.
pub struct WorldRenderPacket {
    objects: Vec<RenderObjectPacket>,
    representation_lod_policy: RepresentationLodPolicy,
    surface: SurfaceRenderPacket,
    geometry_vertices: Vec<GridVertex>,
    geometry_ranges: Vec<GeometryRange>,
    shadow_proxies: Vec<ShadowProxyInstance>,
    dab_ranges: Vec<DabRange>,
    dab_layers: Vec<DabLayerPacket>,
}

impl WorldRenderPacket {
    pub(crate) fn from_parts(
        objects: Vec<RenderObjectPacket>,
        representation_lod_policy: RepresentationLodPolicy,
        surface: SurfaceRenderPacket,
        geometry: WorldGeometryPacket,
        dab_ranges: Vec<DabRange>,
        dab_layers: Vec<DabLayerPacket>,
    ) -> Self {
        let WorldGeometryPacket {
            vertices: geometry_vertices,
            ranges: geometry_ranges,
            shadow_proxies,
        } = geometry;
        Self {
            objects,
            representation_lod_policy,
            surface,
            geometry_vertices,
            geometry_ranges,
            shadow_proxies,
            dab_ranges,
            dab_layers,
        }
    }

    pub fn objects(&self) -> &[RenderObjectPacket] {
        &self.objects
    }

    pub fn representation_objects(&self) -> impl Iterator<Item = RepresentationObject> + '_ {
        self.objects.iter().map(|object| RepresentationObject {
            id: object.object_id.0,
            anchor: object.anchor,
        })
    }

    pub fn representation_lod_policy(&self) -> RepresentationLodPolicy {
        self.representation_lod_policy
    }

    pub fn surface(&self) -> &SurfaceRenderPacket {
        &self.surface
    }

    pub fn geometry_vertices(&self) -> &[GridVertex] {
        &self.geometry_vertices
    }

    pub fn geometry_ranges(&self) -> &[GeometryRange] {
        &self.geometry_ranges
    }

    pub fn shadow_proxies(&self) -> &[ShadowProxyInstance] {
        &self.shadow_proxies
    }

    pub fn dab_ranges(&self) -> &[DabRange] {
        &self.dab_ranges
    }

    /// Compatibility accessor for the current tree renderer.
    #[allow(dead_code)]
    pub fn tree_vertices(&self) -> &[GridVertex] {
        self.geometry_vertices()
    }

    /// Compatibility accessor for the current tree renderer.
    #[allow(dead_code)]
    pub fn tree_geometry_ranges(&self) -> &[GeometryRange] {
        self.geometry_ranges()
    }

    /// Compatibility accessor for the current tree renderer.
    #[allow(dead_code)]
    pub fn tree_dab_ranges(&self) -> &[DabRange] {
        self.dab_ranges()
    }

    pub fn dab_layers(&self) -> &[DabLayerPacket] {
        &self.dab_layers
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColliderPacket {
    pub object_id: ObjectId,
    pub center: Vec3,
    pub half_height: f32,
    pub radius: f32,
}

#[derive(Clone, Debug)]
pub struct TerrainPhysicsPacket {
    surface: SurfaceRaster,
}

impl TerrainPhysicsPacket {
    pub fn extent(&self) -> f32 {
        self.surface.extent()
    }

    pub fn resolution(&self) -> u32 {
        self.surface.resolution()
    }

    pub fn heights(&self) -> &[f32] {
        self.surface.heights()
    }

    pub fn surface(&self) -> &SurfaceRaster {
        &self.surface
    }
}

/// Physics-ready static collider data derived from one world build output.
pub struct PhysicsPacket {
    terrain: TerrainPhysicsPacket,
    tree_colliders: Vec<ColliderPacket>,
}

impl PhysicsPacket {
    pub(crate) fn from_parts(surface: SurfaceRaster, colliders: Vec<ColliderPacket>) -> Self {
        Self {
            terrain: TerrainPhysicsPacket { surface },
            tree_colliders: colliders,
        }
    }

    pub fn terrain(&self) -> &TerrainPhysicsPacket {
        &self.terrain
    }

    pub fn tree_colliders(&self) -> &[ColliderPacket] {
        &self.tree_colliders
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::{
        paint::{DabGpu, DabLayerKind},
        runtime::representation_lod::{
            RepresentationBand, RepresentationLodState, RepresentationWeights,
        },
        world::WorldDefinition,
        world_source::{WorldBuildOutput, WorldSource},
    };
    use crate::worlds::autumn::AutumnWorldBuilder;

    #[test]
    fn packets_are_derived_from_the_shared_layout() {
        let WorldBuildOutput {
            surface_raster: surface,
            layout,
            render_packet: render,
            physics_packet: physics,
            ..
        } = AutumnWorldBuilder.build(WorldDefinition::autumn_stage1(), &mut |_, _| {});

        assert!(!render.tree_vertices().is_empty());
        assert_eq!(render.tree_geometry_ranges().len(), render.objects().len());
        assert_eq!(render.tree_dab_ranges().len(), render.objects().len());
        for ((object, geometry), dabs) in render
            .objects()
            .iter()
            .zip(render.tree_geometry_ranges())
            .zip(render.tree_dab_ranges())
        {
            assert_eq!(object.object_id, dabs.object_id);
            assert!(geometry.count > 0);
            assert!(dabs.count > 0);
        }
        assert!(
            render
                .dab_layers()
                .iter()
                .any(|layer| layer.kind() == DabLayerKind::Tree && !layer.dabs().is_empty())
        );
        assert_eq!(render.objects().len(), layout.objects().len());
        assert_eq!(
            render.representation_objects().count(),
            render.objects().len()
        );
        assert_eq!(render.objects()[0].object_id.0, 0);
        assert!(render.representation_lod_policy().near_end > 0.0);
        let representation = render.objects()[0].representation_packet(RepresentationLodState {
            object_id: 0,
            distance: 0.0,
            band: RepresentationBand::Near,
            weights: RepresentationWeights {
                near: 1.0,
                ..Default::default()
            },
        });
        assert_eq!(representation.geometry_weights, representation.dab_weights);
        assert_eq!(representation.dab_weights, representation.shadow_weights);
        assert_eq!(render.surface().resolution(), surface.resolution());
        assert_eq!(physics.tree_colliders().len(), layout.objects().len());
        assert_eq!(physics.terrain().resolution(), surface.resolution());
        assert_eq!(physics.terrain().heights(), surface.heights());
        assert_eq!(
            physics.tree_colliders()[0].object_id,
            layout.objects()[0].id
        );
    }

    #[test]
    fn floor_layers_use_ring_replacement_profile() {
        let WorldBuildOutput {
            render_packet: render,
            ..
        } = AutumnWorldBuilder.build(WorldDefinition::autumn_stage1(), &mut |_, _| {});

        for layer in render.dab_layers().iter().filter(|layer| {
            matches!(
                layer.kind(),
                DabLayerKind::TreeFloor
                    | DabLayerKind::Foliage
                    | DabLayerKind::Undergrowth
                    | DabLayerKind::Flowers
            )
        }) {
            assert!(
                layer
                    .dabs()
                    .iter()
                    .map(|dab| DabGpu::from_dab(*dab).effects[3])
                    .all(|profile| profile == 3.0)
            );
        }
    }
}
