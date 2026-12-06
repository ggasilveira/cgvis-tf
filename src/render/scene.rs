use crate::render::asset_id::*;
use crate::render::light::Light;
use crate::render::model::Model;
use glam::prelude::*;
use slotmap::{SlotMap, new_key_type};

new_key_type! {
    pub struct InstanceKey;
    /// A light added from code (`Context::add_light`).
    pub struct LightId;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mobility {
    Static,  // trees, rocks, houses: never moves after load
    Dynamic, // doors, physics props, anything that moves or is spawned
}

/// Bits of `Visibility::mask` and of the camera's view kind: which views
/// draw an instance.
pub const VIEW_MAIN: u32 = 1 << 0;
pub const VIEW_REFLECTION: u32 = 1 << 1;

/// Which views draw an instance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Visibility {
    Hidden,
    #[default]
    All,
    /// Hidden in mirror reflections.
    MainViewOnly,
    /// Only seen in mirror reflections, e.g. the first-person player's body.
    ReflectionsOnly,
}
impl Visibility {
    pub fn mask(self) -> u32 {
        match self {
            Visibility::Hidden => 0,
            Visibility::All => VIEW_MAIN | VIEW_REFLECTION,
            Visibility::MainViewOnly => VIEW_MAIN,
            Visibility::ReflectionsOnly => VIEW_REFLECTION,
        }
    }
}

/// Per-instance bone transforms, for posing a model's nodes from code.
pub struct Pose {
    /// Local transform of each model node (relative to its parent).
    pub local: Vec<Mat4>,
    /// `local` accumulated down the hierarchy; refreshed by `update`.
    pub model_space: Vec<Mat4>,
    /// `local` changed since `model_space` was computed.
    pub dirty: bool,
}
impl Pose {
    /// The model's rest pose.
    pub fn rest(model: &Model) -> Self {
        Self {
            local: model.nodes.iter().map(|n| n.local).collect(),
            model_space: model.nodes.iter().map(|n| n.model_space).collect(),
            dirty: false,
        }
    }
    pub fn update(&mut self, model: &Model) {
        if !self.dirty {
            return;
        }
        // Parents come first in `nodes`, so one pass in order is enough.
        for (i, node) in model.nodes.iter().enumerate() {
            self.model_space[i] = match node.parent {
                Some(p) => self.model_space[p] * self.local[i],
                None => self.local[i],
            };
        }
        self.dirty = false;
    }
}

pub struct Instance {
    pub model: ModelId,
    pub transform: Mat4,
    pub mobility: Mobility,
    pub bodies: Vec<RigidBodyHandle>, // physics colliders for this instance
    /// Posed bones; None means the model's rest pose. A posed instance is
    /// always drawn from the dynamic instance buffer.
    pub pose: Option<Pose>,
    pub visibility: Visibility,
}

pub struct Scene {
    pub instances: SlotMap<InstanceKey, Instance>,
    /// Lights added from code. Lights from models (`Model::lights`) aren't
    /// here: they follow their instance (see `collect_lights`).
    pub lights: SlotMap<LightId, Light>,
    pub spawn_point: Vec3,
    dynamic_dirty: bool, // set when a dynamic instance changes
}
impl Scene {
    pub fn new() -> Self {
        Self {
            instances: SlotMap::with_key(),
            lights: SlotMap::with_key(),
            spawn_point: Vec3::ZERO,
            dynamic_dirty: true,
        }
    }
}

impl Scene {
    /// Every light this frame, in world space: code lights, then each
    /// instance's light nodes placed by its (possibly posed) transform.
    pub fn collect_lights(&self, assets: &crate::render::asset_manager::AssetManager) -> Vec<Light> {
        let mut out: Vec<Light> = self.lights.values().cloned().collect();
        for instance in self.instances.values() {
            let model = assets.get_model(instance.model);
            for (node, light) in &model.lights {
                let model_space = match &instance.pose {
                    Some(pose) => pose.model_space[*node],
                    None => model.nodes[*node].model_space,
                };
                out.push(light.transformed(instance.transform * model_space));
            }
        }
        out
    }
}

// dummy struct
pub struct RigidBodyHandle;
