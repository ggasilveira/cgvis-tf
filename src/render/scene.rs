use crate::render::asset_id::*;
use crate::render::light::Light;
use crate::render::model::Model;
use glam::prelude::*;
use slotmap::{SlotMap, new_key_type};

new_key_type! { pub struct InstanceKey; }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mobility {
    Static,  // trees, rocks, houses: never moves after load
    Dynamic, // doors, physics props, anything that moves or is spawned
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
}

pub struct Scene {
    pub instances: SlotMap<InstanceKey, Instance>,
    pub lights: Vec<Light>,
    pub spawn_point: Vec3,
    dynamic_dirty: bool, // set when a dynamic instance changes
}
impl Scene {
    pub fn new() -> Self {
        Self {
            instances: SlotMap::with_key(),
            lights: Vec::new(),
            spawn_point: Vec3::ZERO,
            dynamic_dirty: true,
        }
    }
}

// dummy struct
pub struct RigidBodyHandle;
