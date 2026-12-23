//! Writes one mesh as a GLB file (binary glTF 2.0), and reads the points of any GLB file.

use godot::builtin::{Basis, Quaternion, Transform3D, Vector3};
use serde_json::Value;

use crate::mesher::Triangles;

/// The game paints a material with this name with its own shader, and draws the ink line.
/// It reads the texture coordinates: u is the distance to the nearest ink line, v the height
/// (0: foot, 1: top).
const PAINT: &str = "classic";

pub fn glb(name: &str, shape: &Triangles, height: f32) -> Vec<u8> {
    let n = shape.points.len();
    let mut data: Vec<u8> = vec![];
    let mut add = |numbers: &[f32]| {
        for v in numbers {
            data.extend(v.to_le_bytes());
        }
    };
    let (mut low, mut high) = (shape.points[0], shape.points[0]);
    for p in &shape.points {
        low = low.coord_min(*p);
        high = high.coord_max(*p);
        add(&[p.x, p.y, p.z]);
    }
    for v in &shape.normals {
        add(&[v.x, v.y, v.z]);
    }
    for (ink, p) in shape.ink.iter().zip(&shape.points) {
        add(&[*ink, p.y / height]);
    }
    // glTF wants the triangles counterclockwise.
    for t in shape.index.chunks(3) {
        for i in [t[0], t[2], t[1]] {
            data.extend((i as u32).to_le_bytes());
        }
    }
    let count = shape.index.len();
    let json = format!(
        concat!(
            r#"{{"asset":{{"version":"2.0","generator":"piecemaker"}},"scene":0,"#,
            r#""scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"{name}","mesh":0}}],"#,
            r#""materials":[{{"name":"{paint}"}}],"#,
            r#""meshes":[{{"name":"{name}","primitives":[{{"#,
            r#""attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":3,"material":0}}]}}],"#,
            r#""accessors":["#,
            r#"{{"bufferView":0,"componentType":5126,"count":{n},"type":"VEC3","min":[{lx},{ly},{lz}],"max":[{hx},{hy},{hz}]}},"#,
            r#"{{"bufferView":1,"componentType":5126,"count":{n},"type":"VEC3"}},"#,
            r#"{{"bufferView":2,"componentType":5126,"count":{n},"type":"VEC2"}},"#,
            r#"{{"bufferView":3,"componentType":5125,"count":{count},"type":"SCALAR"}}],"#,
            r#""bufferViews":["#,
            r#"{{"buffer":0,"byteOffset":0,"byteLength":{points},"target":34962}},"#,
            r#"{{"buffer":0,"byteOffset":{points},"byteLength":{points},"target":34962}},"#,
            r#"{{"buffer":0,"byteOffset":{uv_at},"byteLength":{uv},"target":34962}},"#,
            r#"{{"buffer":0,"byteOffset":{index_at},"byteLength":{index},"target":34963}}],"#,
            r#""buffers":[{{"byteLength":{all}}}]}}"#,
        ),
        name = name,
        paint = PAINT,
        n = n,
        count = count,
        lx = low.x,
        ly = low.y,
        lz = low.z,
        hx = high.x,
        hy = high.y,
        hz = high.z,
        points = n * 12,
        uv_at = n * 24,
        uv = n * 8,
        index_at = n * 32,
        index = count * 4,
        all = data.len(),
    );
    let mut json = json.into_bytes();
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut out = b"glTF".to_vec();
    let word = |v: usize| (v as u32).to_le_bytes();
    out.extend(word(2));
    out.extend(word(12 + 8 + json.len() + 8 + data.len()));
    out.extend(word(json.len()));
    out.extend(b"JSON");
    out.extend(json);
    out.extend(word(data.len()));
    out.extend(b"BIN\0");
    out.extend(data);
    out
}

/// Three numbers.
pub fn vector(v: &Value) -> Option<Vector3> {
    let [x, y, z] = numbers(v)?;
    Some(Vector3::new(x, y, z))
}

fn numbers<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let all: Option<Vec<f32>> = v
        .as_array()?
        .iter()
        .map(|n| Some(n.as_f64()? as f32).filter(|n| n.is_finite()))
        .collect();
    all?.try_into().ok()
}

/// All points of the triangles, at their places in the scene.
pub fn points(file: &[u8]) -> Result<Vec<Vector3>, String> {
    let (json, data) = chunks(file).ok_or("not a GLB file (glTF 2.0)")?;
    let json: Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let list = |name: &str| json[name].as_array().map_or(&[][..], Vec::as_slice);
    let nodes = list("nodes");
    let mut parents = vec![None; nodes.len()];
    for (i, node) in nodes.iter().enumerate() {
        for child in node["children"].as_array().into_iter().flatten() {
            if let Some(parent) = child.as_u64().and_then(|c| parents.get_mut(c as usize)) {
                *parent = Some(i);
            }
        }
    }
    let mut out = vec![];
    for (i, node) in nodes.iter().enumerate() {
        let Some(mesh) = node["mesh"].as_u64() else {
            continue;
        };
        let mut at = place(node).ok_or("a node has a bad place")?;
        let mut parent = parents[i];
        // A bad file can have a ring of parents.
        for _ in 0..nodes.len() {
            let Some(up) = parent else { break };
            at = place(&nodes[up]).ok_or("a node has a bad place")? * at;
            parent = parents[up];
        }
        let parts = &json["meshes"][mesh as usize]["primitives"];
        for part in parts.as_array().into_iter().flatten() {
            // 4: triangles.
            if part["mode"].as_u64().unwrap_or(4) != 4 {
                continue;
            }
            let accessor = part["attributes"]["POSITION"].as_u64();
            let accessor = &json["accessors"][accessor.ok_or("a mesh has no points")? as usize];
            let found = read(&json, accessor, data)
                .ok_or("cannot read the points. Is the mesh compressed? Export it without that")?;
            out.extend(found.into_iter().map(|p| at * p));
        }
    }
    if out.is_empty() || out.iter().any(|p| !p.is_finite()) {
        return Err("no good triangles".into());
    }
    Ok(out)
}

/// The JSON part and the binary part.
fn chunks(file: &[u8]) -> Option<(&[u8], &[u8])> {
    let word = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    if !file.starts_with(b"glTF") || word(4)? != 2 {
        return None;
    }
    let chunk = |at: usize, kind: &[u8; 4]| {
        let start = at + 8;
        let part = file.get(start..start.checked_add(word(at)? as usize)?)?;
        (file.get(at + 4..start)? == kind).then_some(part)
    };
    let json = chunk(12, b"JSON")?;
    Some((json, chunk(20 + json.len(), b"BIN\0").unwrap_or(&[])))
}

/// Where a node is in its parent.
fn place(node: &Value) -> Option<Transform3D> {
    if let Some(m) = node.get("matrix") {
        let m: [f32; 16] = numbers(m)?;
        let column = |i: usize| Vector3::new(m[4 * i], m[4 * i + 1], m[4 * i + 2]);
        let basis = Basis::from_cols(column(0), column(1), column(2));
        return Some(Transform3D::new(basis, column(3)));
    }
    let three = |name: &str, default| node.get(name).map_or(Some(default), vector);
    let turn = match node.get("rotation") {
        Some(v) => {
            let [x, y, z, w] = numbers(v)?;
            let turn = Quaternion::new(x, y, z, w);
            if turn.length() < 1e-6 {
                return None;
            }
            Basis::from_quaternion(turn.normalized())
        }
        None => Basis::IDENTITY,
    };
    let basis = turn * Basis::from_scale(three("scale", Vector3::ONE)?);
    Some(Transform3D::new(
        basis,
        three("translation", Vector3::ZERO)?,
    ))
}

fn read(json: &Value, accessor: &Value, data: &[u8]) -> Option<Vec<Vector3>> {
    let number = |v: &Value, default| match v {
        Value::Null => Some(default),
        v => usize::try_from(v.as_u64()?).ok(),
    };
    // 5126: 32-bit floats.
    let plain = accessor["componentType"] == 5126
        && accessor["type"] == "VEC3"
        && accessor.get("sparse").is_none();
    let view = &json["bufferViews"][number(accessor.get("bufferView")?, 0)?];
    if !plain || view.get("extensions").is_some() || number(&view["buffer"], 0)? != 0 {
        return None;
    }
    let from = number(&view["byteOffset"], 0)?;
    let part = data.get(from..from.checked_add(number(&view["byteLength"], 0)?)?)?;
    let (start, step) = (
        number(&accessor["byteOffset"], 0)?,
        number(&view["byteStride"], 12)?,
    );
    (0..number(&accessor["count"], 0)?)
        .map(|i| {
            let at = i.checked_mul(step)?.checked_add(start)?;
            let bytes = part.get(at..at.checked_add(12)?)?;
            let n = |k: usize| f32::from_le_bytes(bytes[k..k + 4].try_into().unwrap());
            Some(Vector3::new(n(0), n(4), n(8)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(nodes: &str) -> Vec<u8> {
        let mut data = vec![];
        for n in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0] {
            data.extend(n.to_le_bytes());
        }
        let mut json = format!(
            r#"{{"asset":{{"version":"2.0"}},"nodes":{nodes},"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}}],"bufferViews":[{{"buffer":0,"byteLength":36}}],"buffers":[{{"byteLength":36}}]}}"#
        )
        .into_bytes();
        json.resize(json.len().next_multiple_of(4), b' ');
        let mut out = b"glTF".to_vec();
        out.extend(2u32.to_le_bytes());
        out.extend(((28 + json.len() + data.len()) as u32).to_le_bytes());
        for (kind, part) in [(b"JSON", json), (b"BIN\0", data)] {
            out.extend((part.len() as u32).to_le_bytes());
            out.extend(kind);
            out.extend(part);
        }
        out
    }

    #[test]
    fn reads_points_in_their_places() {
        // The child is 1 up. Its parent is twice as large and turned a quarter around x.
        let f = file(
            r#"[{"children":[1],"scale":[2,2,2],"rotation":[0.70710678,0,0,0.70710678]},{"mesh":0,"translation":[0,1,0]}]"#,
        );
        let p = points(&f).unwrap();
        for (p, want) in p
            .iter()
            .zip([(0.0, 0.0, 2.0), (2.0, 0.0, 2.0), (0.0, 0.0, 6.0)])
        {
            let want = Vector3::new(want.0, want.1, want.2);
            assert!(p.distance_to(want) < 1e-4, "{p} {want}");
        }
    }

    #[test]
    fn refuses_bad_files() {
        let f = file(r#"[{"mesh":0}]"#);
        assert_eq!(points(&f).unwrap().len(), 3);
        for end in 0..f.len() {
            assert!(points(&f[..end]).is_err());
        }
        assert!(points(&file(r#"[{"mesh":7}]"#)).is_err());
        // A ring of parents must end.
        let _ = points(&file(r#"[{"mesh":0,"children":[0],"scale":[2,2,2]}]"#));
    }
}
