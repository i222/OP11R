use glam::Vec2;

use crate::{
    surface_field::SurfaceRaster,
    tree::{self, TreeLayout, TreeSource, TreeSpecies},
    world_seed::{GenerationContext, SeedDomain, WorldSeed},
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ObjectId(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorldObjectKind {
    Tree,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorldTier {
    Near,
    Middle,
    Far,
}

impl WorldTier {
    pub const ALL: [Self; 3] = [Self::Near, Self::Middle, Self::Far];

    pub const fn from_corridor(distance: f32) -> Self {
        if distance < 40.0 {
            Self::Near
        } else if distance < 92.0 {
            Self::Middle
        } else {
            Self::Far
        }
    }

    pub const fn level(self) -> u8 {
        match self {
            Self::Near => 0,
            Self::Middle => 1,
            Self::Far => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RenderLayer {
    Underpainting,
    Geometry,
    StaticDabs,
    DynamicDabs,
    Shadow,
}

impl RenderLayer {
    pub const ALL: [Self; 5] = [
        Self::Underpainting,
        Self::Geometry,
        Self::StaticDabs,
        Self::DynamicDabs,
        Self::Shadow,
    ];
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RenderLayerMask(u8);

impl RenderLayerMask {
    pub const UNDERPAINTING: Self = Self(1 << 0);
    pub const GEOMETRY: Self = Self(1 << 1);
    pub const STATIC_DABS: Self = Self(1 << 2);
    pub const DYNAMIC_DABS: Self = Self(1 << 3);
    pub const SHADOW: Self = Self(1 << 4);

    pub const fn tree_default() -> Self {
        Self(Self::GEOMETRY.0 | Self::STATIC_DABS.0 | Self::DYNAMIC_DABS.0 | Self::SHADOW.0)
    }

    pub const fn tree_for_tier(tier: WorldTier) -> Self {
        match tier {
            WorldTier::Near => Self::tree_default(),
            WorldTier::Middle | WorldTier::Far => {
                Self(Self::GEOMETRY.0 | Self::STATIC_DABS.0 | Self::SHADOW.0)
            }
        }
    }

    pub const fn contains(self, layer: RenderLayer) -> bool {
        let bit = match layer {
            RenderLayer::Underpainting => Self::UNDERPAINTING.0,
            RenderLayer::Geometry => Self::GEOMETRY.0,
            RenderLayer::StaticDabs => Self::STATIC_DABS.0,
            RenderLayer::DynamicDabs => Self::DYNAMIC_DABS.0,
            RenderLayer::Shadow => Self::SHADOW.0,
        };
        self.0 & bit != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisibilityRange {
    pub near: f32,
    pub far: f32,
}

impl VisibilityRange {
    pub const fn tree_for_tier(tier: WorldTier) -> Self {
        match tier {
            WorldTier::Near => Self {
                near: 0.0,
                far: 84.0,
            },
            WorldTier::Middle => Self {
                near: 28.0,
                far: 176.0,
            },
            WorldTier::Far => Self {
                near: 92.0,
                far: 560.0,
            },
        }
    }

    pub fn contains(self, distance: f32) -> bool {
        distance >= self.near && distance <= self.far
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ColliderKind {
    None,
    Capsule,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldObject {
    pub id: ObjectId,
    pub kind: WorldObjectKind,
    pub source: TreeSource,
    pub ground: Vec2,
    pub scale: f32,
    pub seed: u32,
    pub species: TreeSpecies,
    pub tier: WorldTier,
    pub render_layers: RenderLayerMask,
    pub visibility: VisibilityRange,
    pub collider: ColliderKind,
    pub casts_shadow: bool,
}

/// Shared static layout for world objects and their derived representations.
///
/// The layout owns the expensive tree geometry description so render and
/// physics consumers cannot silently generate different versions of the same
/// object.
pub struct WorldLayout {
    objects: Vec<WorldObject>,
    tree_layouts: Vec<TreeLayout>,
}

impl WorldLayout {
    #[allow(dead_code)]
    pub fn new(surface: &SurfaceRaster) -> Self {
        Self::new_with_generation(surface, GenerationContext::new(WorldSeed::STAGE1, 1))
    }

    pub fn new_with_generation(surface: &SurfaceRaster, generation: GenerationContext) -> Self {
        let instances = tree::population(surface, generation.stream(SeedDomain::Forest));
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
                    source: instance.source,
                    ground: instance.ground,
                    scale: instance.scale,
                    seed: instance.seed,
                    species: instance.species,
                    tier,
                    render_layers: RenderLayerMask::tree_for_tier(tier),
                    visibility: VisibilityRange::tree_for_tier(tier),
                    collider: if tier == WorldTier::Near {
                        ColliderKind::Capsule
                    } else {
                        ColliderKind::None
                    },
                    casts_shadow: true,
                }
            })
            .collect();
        let tree_layouts = tree::layouts_for(surface, &instances);

        debug_assert_eq!(
            objects.len(),
            tree_layouts.len(),
            "tree metadata and generated layouts must stay aligned"
        );

        Self {
            objects,
            tree_layouts,
        }
    }

    pub fn objects(&self) -> &[WorldObject] {
        &self.objects
    }

    pub fn tree_layouts(&self) -> &[TreeLayout] {
        &self.tree_layouts
    }

    pub fn tree_bases(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.objects.iter().map(|object| object.ground)
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use super::{ColliderKind, ObjectId, WorldLayout, WorldObjectKind, WorldTier};
    use crate::surface_field::SurfaceField;

    #[test]
    fn stage1_tree_metadata_and_layouts_share_identity() {
        let surface = SurfaceField::new().rasterize(289);
        let layout = WorldLayout::new(&surface);

        assert_eq!(layout.objects().len(), layout.tree_layouts().len());
        assert_eq!(layout.objects()[0].id, ObjectId(0));
        assert_eq!(layout.objects()[0].kind, WorldObjectKind::Tree);
        assert_eq!(layout.objects()[0].tier, WorldTier::Near);
        assert_eq!(layout.objects()[0].collider, ColliderKind::Capsule);
        assert_eq!(layout.tree_bases().next(), Some(Vec2::new(5.0, 2.0)));
    }

    #[test]
    fn stage2_population_has_stable_tiers_and_selective_colliders() {
        let definition = crate::world::WorldDefinition::autumn_stage2();
        let surface = SurfaceField::from_config(definition.config).rasterize(257);
        let first = WorldLayout::new_with_generation(&surface, definition.generation());
        let second = WorldLayout::new_with_generation(&surface, definition.generation());

        assert!(first.objects().len() > 100);
        assert_eq!(first.objects(), second.objects());
        assert_eq!(first.objects().len(), first.tree_layouts().len());
        let mut ids: Vec<_> = first.objects().iter().map(|object| object.id).collect();
        ids.sort_unstable_by_key(|id| id.0);
        ids.dedup();
        assert_eq!(ids.len(), first.objects().len());
        assert!(
            first
                .objects()
                .iter()
                .any(|object| object.tier == WorldTier::Near)
        );
        assert!(
            first
                .objects()
                .iter()
                .any(|object| object.tier == WorldTier::Middle)
        );
        assert!(
            first
                .objects()
                .iter()
                .any(|object| object.tier == WorldTier::Far)
        );
        assert!(
            first
                .objects()
                .iter()
                .filter(|object| object.tier == WorldTier::Near)
                .all(|object| object.collider == ColliderKind::Capsule)
        );
        assert!(
            first
                .objects()
                .iter()
                .filter(|object| object.tier != WorldTier::Near)
                .all(|object| object.collider == ColliderKind::None)
        );
        assert!(
            first
                .objects()
                .iter()
                .any(|object| object.species == crate::tree::TreeSpecies::Oak)
        );
    }
}
