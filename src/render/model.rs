use super::frustum::Aabb;
use super::asset_id::{MaterialId, MeshId};
use super::buffer::Buffer;
use super::vertex::*;
use super::light::Light;
use glam::{Mat4, Vec3};

pub struct Mesh {
    pub vertex_buffer: Buffer<[ModelVertex]>,
    pub index_buffer: Buffer<[ModelIndex]>,
    pub num_elements: u32,
    pub material: MaterialId,
    /// Bone indices and weights per vertex (vertex buffer slot 1), when the
    /// mesh has them. Only used when its node has a skin.
    pub skin_buffer: Option<Buffer<[SkinVertex]>>,
    /// CPU copy of the geometry, for baking (e.g. the grass heightmap).
    pub positions: Vec<Vec3>,
    pub indices: Vec<u32>,
    /// Box around the vertices, in the mesh's own space (bind pose, for
    /// skinned meshes), for culling.
    pub bounds: Aabb,
}

pub struct Model {
    /// Parents always come before their children.
    pub nodes: Vec<Node>,
    pub roots: Vec<usize>,
    pub skins: Vec<Skin>,
    /// Indices of the `NodeKind::Mirror` nodes.
    pub mirrors: Vec<usize>,
    /// Lights from the file (KHR_lights_punctual): the node each is on, and
    /// the light in that node's space (at the origin, facing -Z).
    pub lights: Vec<(usize, Light)>,
}
impl Model {
    pub fn node_index(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }
}

/// The bones that deform a skinned mesh.
pub struct Skin {
    /// Node of each joint. A vertex's joint index `j` refers to `joints[j]`.
    pub joints: Vec<usize>,
    /// Takes a vertex from the mesh's space into joint `j`'s rest space.
    pub inverse_bind: Vec<Mat4>,
}

#[derive(Debug, Clone)]
pub enum NodeKind {
    Mesh(Vec<MeshId>),
    /// A `COL_` node: not drawn. Holds its walls as model-space segments
    /// (vertical triangles flattened to a line on the xz plane).
    Collider(Vec<[Vec3; 2]>),
    /// A `MIRROR_` node: a flat mesh that shows a planar reflection. Drawn by
    /// the mirror renderer, not with the other meshes. The plane is in the
    /// node's own space.
    Mirror {
        meshes: Vec<MeshId>,
        /// Unit normal of the plane, toward the side the mesh faces.
        normal: Vec3,
        /// Center of the mesh, on the plane.
        center: Vec3,
        /// Farthest vertex from `center`, for culling.
        radius: f32,
    },
    Empty,
}
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub local: Mat4,       // relative from parent, straight from GLTF
    pub model_space: Mat4, // precomputed, relative to model root
    pub kind: NodeKind,
    /// Index into `Model::skins` if the node's meshes are skinned. The node's
    /// own transform is then ignored: the joints place the vertices.
    pub skin: Option<usize>,
}
