//! GLB: a heading, a tree of nodes as JSON, and the numbers of the triangles behind it. Written after the specification of glTF 2.0
//! (Khronos Group, ISO/IEC 12113). glTF has metres and Y up, so one node above all others turns the drawing.

use std::collections::HashMap;

use frato_geom::{DVec3, Frame, Mesh};
use serde_json::{Map, Value, json};

use crate::{Item, MeshError, Result, Surface, Written, origin};

/// Metres in a millimetre.
const METRES: f64 = 0.001;

const FLOAT: u32 = 5126;
const UNSIGNED: u32 = 5125;
const CORNERS: u32 = 34962;
const INDICES: u32 = 34963;

/// Where the numbers of a mesh are.
#[derive(Clone, Copy)]
struct Shape {
    positions: usize,
    normals: usize,
    indices: usize,
}

#[derive(Default)]
struct Parts {
    data: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    materials: Vec<Value>,
    meshes: Vec<Value>,
}

impl Parts {
    /// Takes the numbers in and answers with the number of their accessor.
    fn take(&mut self, data: &[u8], target: u32, mut accessor: Value) -> usize {
        let view = json!({
            "buffer": 0,
            "byteOffset": self.data.len(),
            "byteLength": data.len(),
            "target": target,
        });
        self.data.extend(data);
        if let Some(own) = accessor.as_object_mut() {
            own.insert("bufferView".to_owned(), json!(self.views.len()));
        }
        self.views.push(view);
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn shape(&mut self, item: &Item<'_>, scale: f64) -> Result<Shape> {
        let Mesh {
            positions,
            normals,
            triangles,
            ..
        } = item.mesh;
        let count = positions.len();
        let is_there = |index: &u32| usize::try_from(*index).is_ok_and(|index| index < count);
        if normals.len() != count || !triangles.iter().flatten().all(is_there) {
            return Err(MeshError::Damaged(item.name.to_owned()));
        }
        let places = positions
            .iter()
            .map(|point| (*point * scale).as_vec3().to_array());
        let places: Vec<[f32; 3]> = places.collect();
        let edge = |of: fn(f32, f32) -> f32| {
            let all = places.iter().copied();
            all.reduce(|a, b| [of(a[0], b[0]), of(a[1], b[1]), of(a[2], b[2])])
        };
        let (low, high) = (edge(f32::min), edge(f32::max));
        let positions = self.take(
            &bytes(&places),
            CORNERS,
            json!({"componentType": FLOAT, "count": count, "type": "VEC3", "min": low, "max": high}),
        );
        let normals = normals.iter().map(|normal| {
            let normal = normal.try_normalize().unwrap_or(DVec3::Z);
            normal.as_vec3().to_array()
        });
        let normals: Vec<[f32; 3]> = normals.collect();
        let normals = self.take(
            &bytes(&normals),
            CORNERS,
            json!({"componentType": FLOAT, "count": count, "type": "VEC3"}),
        );
        let numbers = triangles.iter().flatten();
        let numbers: Vec<u8> = numbers.flat_map(|index| index.to_le_bytes()).collect();
        let indices = self.take(
            &numbers,
            INDICES,
            json!({"componentType": UNSIGNED, "count": triangles.len() * 3, "type": "SCALAR"}),
        );
        Ok(Shape {
            positions,
            normals,
            indices,
        })
    }
}

fn bytes(points: &[[f32; 3]]) -> Vec<u8> {
    let numbers = points.iter().flatten();
    numbers.flat_map(|number| number.to_le_bytes()).collect()
}

/// A colour of the screen as light, which glTF counts with.
fn light(part: u8) -> f64 {
    let part = f64::from(part) / 255.0;
    if part <= 0.040_45 {
        part / 12.92
    } else {
        ((part + 0.055) / 1.055).powf(2.4)
    }
}

fn material(name: &str, colour: [u8; 3], surface: Surface) -> Value {
    let [r, g, b] = colour.map(light);
    let (metal, rough, seen) = match surface {
        Surface::Dull => (0.0, 0.9, 1.0),
        Surface::Metal => (0.8, 0.4, 1.0),
        Surface::Glass => (0.0, 0.1, 0.35),
    };
    let mut material = json!({
        "pbrMetallicRoughness": {
            "baseColorFactor": [r, g, b, seen],
            "metallicFactor": metal,
            "roughnessFactor": rough,
        },
        // A surface without an inside is seen from both sides.
        "doubleSided": true,
    });
    if let Some(own) = material.as_object_mut() {
        if !name.is_empty() {
            own.insert("name".to_owned(), json!(name));
        }
        if surface == Surface::Glass {
            own.insert("alphaMode".to_owned(), json!("BLEND"));
        }
    }
    material
}

/// The place of a frame, column by column.
fn matrix(frame: &Frame, from: DVec3, scale: f64) -> [f64; 16] {
    let ([x, y, z], o) = (
        [frame.x(), frame.y(), frame.z()],
        (frame.origin() - from) * scale,
    );
    [
        x.x, x.y, x.z, 0.0, y.x, y.y, y.z, 0.0, z.x, z.y, z.z, 0.0, o.x, o.y, o.z, 1.0,
    ]
}

/// The items as one GLB file, `scale` times as large as they are. Each is a node with its name, and has its number in the lists
/// and its material under `extras`.
pub fn glb(title: &str, items: &[Item<'_>], scale: f64) -> Result<Written> {
    let moved_from = origin(items)?;
    let from = moved_from.unwrap_or_default();
    let scale = scale * METRES;
    let mut parts = Parts::default();
    let mut shapes: HashMap<*const Mesh, Shape> = HashMap::new();
    let mut looks: HashMap<(&str, [u8; 3], Surface), usize> = HashMap::new();
    let mut meshes: HashMap<(*const Mesh, usize), usize> = HashMap::new();
    // The first one turns Z up to Y up and holds all others.
    let mut nodes = vec![Value::Null];
    for item in items {
        if item.mesh.triangles.is_empty() {
            continue;
        }
        let at = std::ptr::from_ref(item.mesh);
        let shape = match shapes.get(&at) {
            Some(shape) => *shape,
            None => {
                let shape = parts.shape(item, scale)?;
                shapes.insert(at, shape);
                shape
            }
        };
        let look = (item.material, item.colour, item.surface);
        let look = *looks.entry(look).or_insert_with(|| {
            let own = material(item.material, item.colour, item.surface);
            parts.materials.push(own);
            parts.materials.len() - 1
        });
        let mesh = *meshes.entry((at, look)).or_insert_with(|| {
            parts.meshes.push(json!({"primitives": [{
                "attributes": {"POSITION": shape.positions, "NORMAL": shape.normals},
                "indices": shape.indices,
                "material": look,
            }]}));
            parts.meshes.len() - 1
        });
        let said = [("number", item.number), ("material", item.material)];
        let said = said.into_iter().filter(|(_, text)| !text.is_empty());
        let extras: Map<String, Value> =
            said.map(|(key, text)| (key.into(), json!(text))).collect();
        nodes.push(json!({
            "name": item.name,
            "mesh": mesh,
            "matrix": matrix(item.frame, from, scale),
            "extras": extras,
        }));
    }
    if nodes.len() == 1 {
        return Err(MeshError::Empty);
    }
    let children: Vec<usize> = (1..nodes.len()).collect();
    if let Some(first) = nodes.first_mut() {
        *first = json!({
            "name": title,
            "children": children,
            "matrix": [1, 0, 0, 0, 0, 0, -1, 0, 0, 1, 0, 0, 0, 0, 0, 1],
        });
    }
    let tree = json!({
        "asset": {"version": "2.0", "generator": "FratoCAD"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": nodes,
        "meshes": parts.meshes,
        "materials": parts.materials,
        "accessors": parts.accessors,
        "bufferViews": parts.views,
        "buffers": [{"byteLength": parts.data.len()}],
    });
    let mut tree = tree.to_string().into_bytes();
    // Both pieces end at a multiple of four, the text with spaces.
    tree.resize(tree.len().next_multiple_of(4), b' ');
    let length = |of: usize| u32::try_from(of).map_err(|_| MeshError::TooLarge);
    let whole = length(12 + 8 + tree.len() + 8 + parts.data.len())?;
    let mut bytes = b"glTF".to_vec();
    bytes.extend(2_u32.to_le_bytes());
    bytes.extend(whole.to_le_bytes());
    for (kind, piece) in [(b"JSON", &tree), (b"BIN\0", &parts.data)] {
        bytes.extend(length(piece.len())?.to_le_bytes());
        bytes.extend(kind);
        bytes.extend(piece);
    }
    Ok(Written { bytes, moved_from })
}
