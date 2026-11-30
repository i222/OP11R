use glam::Vec3;

use crate::{
    dab::{Dab, DabLayerKind},
    flower_dabs, foliage_dabs,
    grid::GridVertex,
    path_dabs,
    representation_lod::{
        RepresentationBand, RepresentationLodPolicy, RepresentationLodState, RepresentationObject,
        RepresentationWeights,
    },
    surface_field::SurfaceRaster,
    tree::{self, TreeGeometryRange, TreeSource, TreeSpecies},
    tree_dabs::{self, TreeDabRange},
    tree_floor_dabs, undergrowth_dabs,
    world_layout::{
        ColliderKind, ObjectId, RenderLayerMask, VisibilityRange, WorldLayout, WorldObjectKind,
        WorldTier,
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderObjectPacket {
    pub object_id: ObjectId,
    pub kind: WorldObjectKind,
    pub source: TreeSource,
    pub species: TreeSpecies,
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
    fn new(kind: DabLayerKind, dabs: Vec<Dab>) -> Self {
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
    tree_vertices: Vec<GridVertex>,
    tree_geometry_ranges: Vec<TreeGeometryRange>,
    tree_dab_ranges: Vec<TreeDabRange>,
    dab_layers: Vec<DabLayerPacket>,
}

impl WorldRenderPacket {
    pub fn from_layout(layout: &WorldLayout, surface: &SurfaceRaster) -> Self {
        let (tree_dabs, tree_dab_ranges) =
            tree_dabs::generate_with_ranges(layout, surface.config().dab_density);
        let (tree_vertices, tree_geometry_ranges) =
            tree::vertices_from_layouts_with_ranges(layout.tree_layouts());
        Self {
            objects: layout
                .objects()
                .iter()
                .map(|object| RenderObjectPacket {
                    object_id: object.id,
                    kind: object.kind,
                    source: object.source,
                    species: object.species,
                    tier: object.tier,
                    anchor: Vec3::new(
                        object.ground.x,
                        surface.height_at(object.ground),
                        object.ground.y,
                    ),
                    render_layers: object.render_layers,
                    visibility: object.visibility,
                    casts_shadow: object.casts_shadow,
                })
                .collect(),
            representation_lod_policy: RepresentationLodPolicy::from_haze(surface.config().haze),
            surface: SurfaceRenderPacket {
                extent: surface.extent(),
                content_extent: surface.content_extent(),
                resolution: surface.resolution(),
                classification_rgba: surface.classification_rgba().to_vec(),
            },
            tree_vertices,
            tree_geometry_ranges,
            tree_dab_ranges,
            dab_layers: vec![
                DabLayerPacket::new(DabLayerKind::Tree, tree_dabs),
                DabLayerPacket::new(
                    DabLayerKind::TreeFloor,
                    tree_floor_dabs::generate(surface, layout),
                ),
                DabLayerPacket::new(DabLayerKind::Path, path_dabs::generate(surface)),
                DabLayerPacket::new(
                    DabLayerKind::Foliage,
                    foliage_dabs::generate(surface, layout),
                ),
                DabLayerPacket::new(
                    DabLayerKind::Undergrowth,
                    undergrowth_dabs::generate(surface, layout),
                ),
                DabLayerPacket::new(
                    DabLayerKind::Flowers,
                    flower_dabs::generate(surface, layout),
                ),
            ],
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

    pub fn tree_vertices(&self) -> &[GridVertex] {
        &self.tree_vertices
    }

    pub fn tree_geometry_ranges(&self) -> &[TreeGeometryRange] {
        &self.tree_geometry_ranges
    }

    pub fn tree_dab_ranges(&self) -> &[TreeDabRange] {
        &self.tree_dab_ranges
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

/// Physics-ready static collider data derived from the shared world layout.
pub struct PhysicsPacket {
    terrain: TerrainPhysicsPacket,
    tree_colliders: Vec<ColliderPacket>,
}

impl PhysicsPacket {
    pub fn from_layout(layout: &WorldLayout, surface: &SurfaceRaster) -> Self {
        debug_assert_eq!(
            layout.objects().len(),
            layout.tree_layouts().len(),
            "physics packet requires aligned object and tree layout registries"
        );

        let tree_colliders = layout
            .objects()
            .iter()
            .zip(layout.tree_layouts())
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

        Self {
            terrain: TerrainPhysicsPacket {
                surface: surface.clone(),
            },
            tree_colliders,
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
    use super::{PhysicsPacket, WorldRenderPacket};
    use crate::dab::{DabGpu, DabLayerKind};
    use crate::{surface_field::SurfaceField, world_layout::WorldLayout};

    #[test]
    fn packets_are_derived_from_the_shared_layout() {
        let surface = SurfaceField::new().rasterize(289);
        let layout = WorldLayout::new(&surface);
        let render = WorldRenderPacket::from_layout(&layout, &surface);
        let physics = PhysicsPacket::from_layout(&layout, &surface);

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
        let representation = render.objects()[0].representation_packet(
            crate::representation_lod::RepresentationLodState {
                object_id: 0,
                distance: 0.0,
                band: crate::representation_lod::RepresentationBand::Near,
                weights: crate::representation_lod::RepresentationWeights {
                    near: 1.0,
                    ..Default::default()
                },
            },
        );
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
        let surface = SurfaceField::new().rasterize(289);
        let layout = WorldLayout::new(&surface);
        let render = WorldRenderPacket::from_layout(&layout, &surface);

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
