//! Generic world object layout and stable object metadata.
//!
//! A world builder owns content-specific geometry and metadata. The engine
//! layout only records object identity, anchors, tier/LOD policy, and physics
//! authority so render and physics packets share one deterministic registry.

use glam::Vec2;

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

    pub const fn default_for(tier: WorldTier) -> Self {
        match tier {
            WorldTier::Near => Self::tree_default(),
            WorldTier::Middle | WorldTier::Far => {
                Self(Self::GEOMETRY.0 | Self::STATIC_DABS.0 | Self::SHADOW.0)
            }
        }
    }

    /// Compatibility helper for the current tree content adapter.
    pub const fn tree_default() -> Self {
        Self(Self::GEOMETRY.0 | Self::STATIC_DABS.0 | Self::DYNAMIC_DABS.0 | Self::SHADOW.0)
    }

    pub const fn for_tier(tier: WorldTier) -> Self {
        Self::default_for(tier)
    }

    /// Compatibility name retained for the current tree content adapter.
    #[allow(dead_code)]
    pub const fn tree_for_tier(tier: WorldTier) -> Self {
        Self::for_tier(tier)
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
    pub const fn for_tier(tier: WorldTier) -> Self {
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

    /// Compatibility name retained for the current tree content adapter.
    #[allow(dead_code)]
    pub const fn tree_for_tier(tier: WorldTier) -> Self {
        Self::for_tier(tier)
    }

    pub fn contains(self, distance: f32) -> bool {
        distance >= self.near && distance <= self.far
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ColliderKind {
    /// The object does not block the wanderer.
    None,
    /// A vertical cylinder that blocks the wanderer and the camera.
    Cylinder,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldObject {
    pub id: ObjectId,
    pub kind: WorldObjectKind,
    /// World-specific content classification interpreted by a builder or
    /// content adapter, never by the shared engine runtime.
    pub content_class: u32,
    pub ground: Vec2,
    pub scale: f32,
    pub seed: u32,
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
}

impl WorldLayout {
    #[allow(dead_code)]
    pub fn empty() -> Self {
        Self {
            objects: Vec::new(),
        }
    }

    /// Creates a layout from builder-owned object metadata.
    ///
    /// Geometry descriptions stay in the world builder because the engine
    /// must not assume that every object is a tree or even has mesh geometry.
    pub fn from_objects(objects: Vec<WorldObject>) -> Self {
        Self { objects }
    }

    pub fn objects(&self) -> &[WorldObject] {
        &self.objects
    }

    pub fn object_bases(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.objects.iter().map(|object| object.ground)
    }

    /// Compatibility name retained for the current tree content adapter.
    pub fn tree_bases(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.object_bases()
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec2;

    use super::{
        ColliderKind, ObjectId, RenderLayerMask, VisibilityRange, WorldLayout, WorldObject,
        WorldObjectKind, WorldTier,
    };

    fn object(id: u32, ground: Vec2, tier: WorldTier, collider: ColliderKind) -> WorldObject {
        WorldObject {
            id: ObjectId(id),
            kind: WorldObjectKind::Tree,
            content_class: id,
            ground,
            scale: 1.0,
            seed: id.wrapping_mul(17),
            tier,
            render_layers: RenderLayerMask::for_tier(tier),
            visibility: VisibilityRange::for_tier(tier),
            collider,
            casts_shadow: true,
        }
    }

    #[test]
    fn builder_owned_objects_keep_stable_identity_and_world_space_bases() {
        let layout = WorldLayout::from_objects(vec![
            object(
                7,
                Vec2::new(5.0, 2.0),
                WorldTier::Near,
                ColliderKind::Cylinder,
            ),
            object(11, Vec2::new(-4.0, 8.0), WorldTier::Far, ColliderKind::None),
        ]);

        assert_eq!(layout.objects().len(), 2);
        assert_eq!(layout.objects()[0].id, ObjectId(7));
        assert_eq!(layout.objects()[0].kind, WorldObjectKind::Tree);
        assert_eq!(
            layout.tree_bases().collect::<Vec<_>>(),
            [Vec2::new(5.0, 2.0), Vec2::new(-4.0, 8.0)]
        );
    }

    #[test]
    fn generic_tier_policy_keeps_near_colliders_selective() {
        let near = object(0, Vec2::ZERO, WorldTier::Near, ColliderKind::Cylinder);
        let far = object(1, Vec2::X, WorldTier::Far, ColliderKind::None);

        assert!(near.render_layers.contains(super::RenderLayer::DynamicDabs));
        assert_eq!(near.collider, ColliderKind::Cylinder);
        assert_eq!(far.collider, ColliderKind::None);
        assert_eq!(WorldTier::from_corridor(12.0), WorldTier::Near);
        assert_eq!(WorldTier::from_corridor(48.0), WorldTier::Middle);
        assert_eq!(WorldTier::from_corridor(120.0), WorldTier::Far);
    }
}
