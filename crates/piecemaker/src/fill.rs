//! Completes a piece set that a person made: from the meshes that are there, it writes the JSON
//! files that are not. It never changes a file, and it opens a mesh only to lay it on its side.
//!
//! A mesh can have any name with the piece in it, and the side if the two sides are different:
//! `pawn.glb`, `White-Pawn.glb`, `BlackPawn.glb`. It is in the folder of its look. In a new set, the
//! meshes can also be directly in the folder of the set: then they move to the right place.
//!
//! If no name has a piece in it, the numbers tell: see `BY_NUMBER`.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use chesscore::{Color, Kind, Piece};
use godot::builtin::{Basis, EulerOrder, Vector3};
use serde_json::Value;

use crate::manifest::{self, Row};
use crate::sets::{self, Look, MANIFEST};
use crate::{glb, lying};

/// Six files with numbers are these pieces. If there are five, the first one is the queen, and
/// also the king.
const BY_NUMBER: [Kind; 6] = [
    Kind::King,
    Kind::Queen,
    Kind::Rook,
    Kind::Bishop,
    Kind::Knight,
    Kind::Pawn,
];
/// A king with the mesh of the queen is larger.
const KING: f32 = 1.2;

/// A mesh in the set, for one piece.
#[derive(Clone)]
struct Mesh {
    look: Look,
    kind: Kind,
    /// None: for both sides.
    side: Option<Color>,
    /// From the folder of the set.
    file: String,
    /// The same, after the files have moved.
    to: String,
    scale: f32,
}

impl Mesh {
    /// The name that the game looks for.
    fn name(&self) -> String {
        name(self.kind, self.side)
    }

    fn change(&self) -> Change {
        Change {
            scale: Vector3::ONE * self.scale,
            ..Change::NONE
        }
    }
}

/// What `fill` did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Done {
    /// From, to. From the folder of the set.
    pub moved: Vec<(String, String)>,
    pub new: Vec<PathBuf>,
}

impl Done {
    pub fn is_empty(&self) -> bool {
        self.moved.is_empty() && self.new.is_empty()
    }
}

fn name(kind: Kind, side: Option<Color>) -> String {
    let [with_side, without] = sets::names(Piece::new(side.unwrap_or(Color::White), kind));
    if side.is_some() {
        with_side
    } else {
        without
    }
}

/// Is it a set, or can it become one?
pub fn has_meshes(set: &Path) -> bool {
    !files(set).is_empty()
}

/// All GLB files: the look if it is in the folder of one, and the path from the folder of the set.
fn files(set: &Path) -> Vec<(Option<Look>, String)> {
    let mut all = vec![];
    for look in [None].into_iter().chain(Look::ALL.map(Some)) {
        let folder = look.map_or("", Look::folder);
        let Ok(entries) = std::fs::read_dir(set.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file) = entry.file_name().into_string() else {
                continue;
            };
            // macOS puts files as "._pawn.glb" in its ZIP files.
            let good = file.to_lowercase().ends_with(".glb") && !file.starts_with('.');
            if good && entry.path().is_file() {
                all.push(match look {
                    Some(look) => (Some(look), format!("{folder}/{file}")),
                    None => (None, file),
                });
            }
        }
    }
    all.sort_by(|a, b| a.1.cmp(&b.1));
    all
}

/// The last number in a name.
fn number(stem: &str) -> Option<u64> {
    let mut parts = stem.rsplit(|c: char| !c.is_ascii_digit());
    parts.find(|p| !p.is_empty())?.parse().ok()
}

/// The files with numbers for one look and side.
type Group = (Look, Option<Color>, Vec<(u64, String)>);

/// `tidy`: files that are directly in the folder of the set will move.
fn meshes(set: &Path, tidy: bool) -> Result<Vec<Mesh>, String> {
    let mut named = vec![];
    let mut numbered: Vec<Group> = vec![];
    for (folder, file) in files(set) {
        let low = file.to_lowercase();
        let stem = low.rsplit('/').next().unwrap_or(&low);
        let stem = stem.trim_end_matches(".glb");
        // All looks can be in one folder: "white-pawn-captured.glb".
        let in_name = || Look::ALL.into_iter().find(|l| stem.contains(l.folder()));
        let look = folder.or_else(in_name).unwrap_or(Look::Normal);
        let side = match (stem.contains("white"), stem.contains("black")) {
            (true, false) => Some(Color::White),
            (false, true) => Some(Color::Black),
            _ => None,
        };
        let mut kinds = Kind::ALL
            .into_iter()
            .filter(|k| stem.contains(&name(*k, None)));
        match (kinds.next(), kinds.next()) {
            (Some(kind), None) => named.push(mesh(look, kind, side, file, tidy)),
            (None, _) => {
                if let Some(n) = number(stem) {
                    match numbered.iter_mut().find(|g| g.0 == look && g.1 == side) {
                        Some(group) => group.2.push((n, file)),
                        None => numbered.push((look, side, vec![(n, file)])),
                    }
                }
            }
            _ => {}
        }
    }
    if !named.is_empty() {
        return Ok(named);
    }
    for (look, side, mut files) in numbered {
        files.sort();
        let kinds = match files.len() {
            6 => &BY_NUMBER[..],
            5 => &BY_NUMBER[1..],
            n => {
                return Err(format!(
                    "{n} meshes have only a number in their names ({} ...). There must be 5 or 6 \
                     for each side, or the names of the pieces",
                    files[0].1
                ))
            }
        };
        if let Some(w) = files.windows(2).find(|w| w[0].0 == w[1].0) {
            return Err(format!("the same number: {} and {}", w[0].1, w[1].1));
        }
        for (kind, (_, file)) in kinds.iter().zip(files) {
            let new = mesh(look, *kind, side, file, tidy);
            if kinds.len() == 5 && *kind == Kind::Queen {
                named.push(Mesh {
                    kind: Kind::King,
                    scale: KING,
                    ..new.clone()
                });
            }
            named.push(new);
        }
    }
    Ok(named)
}

fn mesh(look: Look, kind: Kind, side: Option<Color>, file: String, tidy: bool) -> Mesh {
    let to = if tidy && !file.contains('/') {
        format!("{}/{}.glb", look.folder(), name(kind, side))
    } else {
        file.clone()
    };
    Mesh {
        look,
        kind,
        side,
        file,
        to,
        scale: 1.0,
    }
}

/// Where a mesh goes: first scale, then rotate, then move.
struct Change {
    scale: Vector3,
    turn: Basis,
    shift: Vector3,
}

impl Change {
    const NONE: Change = Change {
        scale: Vector3::ONE,
        turn: Basis::IDENTITY,
        shift: Vector3::ZERO,
    };

    /// The text of a placeholder file.
    fn json(&self, mesh: &str) -> String {
        let list = |v: Vector3| {
            // + 0.0: no "-0".
            let [x, y, z] = [v.x, v.y, v.z].map(|n| (n * 1e4).round() / 1e4 + 0.0);
            format!("[{x}, {y}, {z}]")
        };
        let mut text = format!("{{ \"mesh\": {}", Value::from(mesh));
        if self.scale != Vector3::ONE {
            text += &format!(", \"scale\": {}", list(self.scale));
        }
        if self.turn != Basis::IDENTITY {
            let degrees =
                self.turn.get_euler_with(EulerOrder::YXZ) * (180.0 / std::f32::consts::PI);
            text += &format!(", \"rotate\": {}", list(degrees));
        }
        if self.shift != Vector3::ZERO {
            text += &format!(", \"move\": {}", list(self.shift));
        }
        text + " }\n"
    }
}

/// Reads a placeholder that a person made.
fn placeholder(file: &Path) -> Result<(String, Change), String> {
    let bad = |why: &str| format!("{}: {why}", file.display());
    let text = std::fs::read_to_string(file).map_err(|e| bad(&e.to_string()))?;
    let json: Value = serde_json::from_str(&text).map_err(|e| bad(&e.to_string()))?;
    let three = |name: &str, default: Vector3| match json.get(name) {
        None => Ok(default),
        Some(v) => glb::vector(v).ok_or(bad(&format!("\"{name}\" must be three numbers"))),
    };
    let mesh = json.get("mesh").and_then(Value::as_str);
    let scale = match json.get("scale").and_then(Value::as_f64) {
        Some(s) => Vector3::ONE * s as f32,
        None => three("scale", Vector3::ONE)?,
    };
    let radians = three("rotate", Vector3::ZERO)? * (std::f32::consts::PI / 180.0);
    Ok((
        mesh.ok_or(bad("needs a \"mesh\""))?.into(),
        Change {
            scale,
            turn: Basis::from_euler(EulerOrder::YXZ, radians),
            shift: three("move", Vector3::ZERO)?,
        },
    ))
}

/// The normal look of a piece.
struct Normal {
    name: String,
    /// The mesh now, and after the files have moved.
    file: String,
    to: String,
    change: Change,
}

/// Puts the files of a new set in their folders, writes the ones that the set does not have, and
/// tells which. If it cannot make a complete set, it changes nothing.
pub fn fill(set: &Path) -> Result<Done, String> {
    let manifest_file = set.join(MANIFEST);
    let is_new = !manifest_file.is_file();
    let mut meshes = meshes(set, is_new)?;
    let manifest_text = manifest_text(&meshes);
    if is_new {
        // The sizes are in the manifest, where a person can change them. Not also in the
        // placeholders.
        meshes.iter_mut().for_each(|m| m.scale = 1.0);
    }
    let mut moved: BTreeMap<String, String> = BTreeMap::new();
    let mut new: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut missing = vec![];
    // Uses this mesh for its look. It needs a placeholder if its name is not the right one.
    let mut take = |m: &Mesh, new: &mut BTreeMap<PathBuf, String>| {
        if m.file != m.to {
            moved.insert(m.file.clone(), m.to.clone());
        }
        let place = format!("{}/{}", m.look.folder(), m.name());
        if m.to != format!("{place}.glb") {
            new.insert(set.join(place + ".json"), m.change().json(&m.to));
        }
    };
    for piece in sets::all_pieces() {
        let normal = match own(set, &meshes, Look::Normal, piece)? {
            Some(m) => {
                take(m, &mut new);
                Normal {
                    name: m.name(),
                    file: m.file.clone(),
                    to: m.to.clone(),
                    change: m.change(),
                }
            }
            None => match sets::file(set, Look::Normal, piece) {
                Ok(file) => there(&file),
                Err(_) => {
                    missing.push(sets::names(piece)[0].clone());
                    continue;
                }
            },
        };
        for look in [Look::Capturing, Look::Captured] {
            if let Some(m) = own(set, &meshes, look, piece)? {
                take(m, &mut new);
                continue;
            }
            let to = set.join(format!("{}/{}.json", look.folder(), normal.name));
            if sets::file(set, look, piece).is_ok() || new.contains_key(&to) {
                continue;
            }
            // Read a placeholder only if it is necessary.
            let read;
            let (from, mesh, change) = if normal.file.ends_with(".json") {
                read = placeholder(&set.join(&normal.file))?;
                (&read.0, &read.0, &read.1)
            } else {
                (&normal.file, &normal.to, &normal.change)
            };
            let text = if look == Look::Capturing {
                change.json(mesh)
            } else {
                lay(set, from, change)?.json(mesh)
            };
            new.insert(to, text);
        }
    }
    if !missing.is_empty() {
        return Err(format!(
            "these pieces have no mesh (.glb) for the normal look: {}",
            missing.join(", ")
        ));
    }
    // Last: this file tells that the set is there.
    let mut new: Vec<(PathBuf, String)> = new.into_iter().collect();
    if is_new {
        new.push((manifest_file, manifest_text));
    }
    let moved: Vec<(String, String)> = moved.into_iter().collect();
    let mut done = Done::default();
    if let Err(e) = write(set, &moved, &new, &mut done) {
        // As before.
        for file in &done.new {
            let _ = std::fs::remove_file(file);
        }
        for (from, to) in &done.moved {
            let _ = std::fs::rename(set.join(to), set.join(from));
        }
        return Err(e);
    }
    Ok(done)
}

/// A normal look that the game finds by its name.
fn there(file: &Path) -> Normal {
    let text =
        |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let file_name = format!("normal/{}", text(file.file_name()));
    // The end in small letters, for the comparison above.
    let is_json = file_name.to_lowercase().ends_with(".json");
    let file_name = match file_name.rsplit_once('.') {
        Some((start, _)) if is_json => format!("{start}.json"),
        _ => file_name,
    };
    Normal {
        name: text(file.file_stem()).to_lowercase(),
        file: file_name.clone(),
        to: file_name,
        change: Change::NONE,
    }
}

fn write(
    set: &Path,
    moved: &[(String, String)],
    new: &[(PathBuf, String)],
    done: &mut Done,
) -> Result<(), String> {
    for (from, to) in moved {
        let bad = |e: std::io::Error| format!("cannot move {from} to {to}: {e}");
        let place = set.join(to);
        std::fs::create_dir_all(place.parent().unwrap_or(set)).map_err(bad)?;
        if place.exists() {
            return Err(format!("cannot move {from}: {to} is there"));
        }
        std::fs::rename(set.join(from), place).map_err(bad)?;
        done.moved.push((from.clone(), to.clone()));
    }
    for (file, text) in new {
        write_new(file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        done.new.push(file.clone());
    }
    Ok(())
}

/// People model a piece that looks at them: along -Y in Blender, which is +z here. The game wants
/// -z, so all pieces turn half around. The captured ones too, but not those that `lay` has laid:
/// their tops are along -z.
fn manifest_text(meshes: &[Mesh]) -> String {
    let rows: Vec<Row> = sets::all_pieces()
        .map(|p| {
            let mesh = |look: Look| {
                let with = |side| {
                    let mut all = meshes.iter();
                    all.find(|m| m.look == look && m.kind == p.kind && m.side == side)
                };
                with(Some(p.color)).or_else(|| with(None))
            };
            let size = mesh(Look::Normal).map_or(1.0, |m| m.scale);
            // A look with no mesh uses the normal one, at the same size.
            let more = |look: Look| mesh(look).map_or(1.0, |m| m.scale / size);
            let turn = if p.color == Color::White { 180.0 } else { 0.0 };
            let has_captured = mesh(Look::Captured).is_some();
            Row {
                size,
                size_capturing: more(Look::Capturing),
                size_captured: more(Look::Captured),
                turn_captured: if has_captured { 180.0 } else { 0.0 },
                ..Row::new(p, turn)
            }
        })
        .collect();
    manifest::text(&rows)
}

/// The best mesh for this look of a piece, if the game does not find it by its name.
fn own<'a>(
    set: &Path,
    meshes: &'a [Mesh],
    look: Look,
    piece: Piece,
) -> Result<Option<&'a Mesh>, String> {
    for side in [Some(piece.color), None] {
        let mut fit = meshes
            .iter()
            .filter(|m| m.look == look && m.kind == piece.kind && m.side == side);
        let Some(first) = fit.next() else {
            continue;
        };
        if sets::with_name(&set.join(look.folder()), &first.name()).is_some() {
            return Ok(None);
        }
        return match fit.next() {
            None => Ok(Some(first)),
            Some(second) => Err(format!(
                "which one is the {}: {} or {}?",
                first.name(),
                first.file,
                second.file
            )),
        };
    }
    Ok(None)
}

fn lay(set: &Path, mesh: &str, first: &Change) -> Result<Change, String> {
    let bad = |why: String| format!("{mesh}: {why}");
    let bytes = std::fs::read(set.join(mesh)).map_err(|e| bad(e.to_string()))?;
    let mut points = glb::points(&bytes).map_err(bad)?;
    for p in &mut points {
        *p = first.turn * (*p * first.scale) + first.shift;
    }
    let l = lying::lying(&points);
    let turn = Basis::from_euler(EulerOrder::YXZ, l.rotate * (std::f32::consts::PI / 180.0));
    Ok(Change {
        scale: first.scale,
        turn: turn * first.turn,
        shift: turn * first.shift + l.shift,
    })
}

/// An error if the file is there.
fn write_new(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut options = std::fs::OpenOptions::new();
    let mut file = options.write(true).create_new(true).open(file)?;
    file.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesher::Triangles;
    use crate::sets::tests::Folder;
    use serde_json::json;

    const LOOKS: [&str; 3] = ["normal", "capturing", "captured"];
    const KINDS: [&str; 6] = ["Pawn", "Knight", "Bishop", "Rook", "Queen", "King"];

    /// A box: 0.4 wide, 1 high.
    fn box_glb() -> Vec<u8> {
        let points: Vec<Vector3> = (0..8)
            .map(|i| {
                let side = |bit: i32| if i & bit == 0 { -0.2 } else { 0.2 };
                Vector3::new(side(1), if i & 2 == 0 { 0.0 } else { 1.0 }, side(4))
            })
            .collect();
        let shape = Triangles {
            normals: vec![Vector3::UP; 8],
            ink: vec![1.0; 8],
            index: vec![0, 1, 2, 5, 6, 7],
            points,
        };
        glb::glb("box", &shape, 1.0)
    }

    fn folder(name: &str, files: &[String]) -> Folder {
        let files: Vec<&str> = files.iter().map(String::as_str).collect();
        let f = Folder::new(name, &files);
        for file in files.iter().filter(|f| f.ends_with(".glb")) {
            std::fs::write(f.0.join(file), box_glb()).unwrap();
        }
        f
    }

    fn six(pattern: &str) -> Vec<String> {
        KINDS.map(|k| pattern.replace('*', k)).to_vec()
    }

    /// The game finds all, each mesh is there, and a second time there is nothing to do.
    fn assert_complete(set: &Path) {
        for piece in sets::all_pieces() {
            for look in Look::ALL {
                let file = sets::file(set, look, piece).unwrap();
                if file.extension().unwrap() == "json" {
                    let (mesh, _) = placeholder(&file).unwrap();
                    assert!(set.join(&mesh).is_file(), "{mesh}");
                }
            }
        }
        assert!(set.join(MANIFEST).is_file());
        assert_eq!(fill(set).unwrap(), Done::default());
    }

    fn manifest(set: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(set.join(MANIFEST)).unwrap()).unwrap()
    }

    fn mesh_of(set: &Path, look: Look, color: Color) -> String {
        let file = sets::file(set, look, Piece::new(color, Kind::Pawn)).unwrap();
        placeholder(&file).unwrap().0
    }

    #[test]
    fn six_files() {
        for (test, pattern) in [("six", "normal/*.glb"), ("six-flat", "My *.glb")] {
            let f = folder(test, &six(pattern));
            fill(&f.0).unwrap();
            assert_complete(&f.0);
            // The box lies on its side: 0.2 up, and its middle over the origin.
            let (_, c) = placeholder(&f.0.join("captured/pawn.json")).unwrap();
            assert!((c.shift - Vector3::new(0.0, 0.2, 0.5)).length() < 1e-3);
            assert!((c.turn * Vector3::UP - Vector3::FORWARD).length() < 1e-3);
            // It has the right direction, so only the pieces on the board turn.
            let json = manifest(&f.0);
            assert_eq!(json["turn"]["white-pawn"], json!([0, 180, 0]));
            assert_eq!(json["turn-captured"]["white-pawn"], json!([0, 0, 0]));
            // The same size.
            let (_, c) = placeholder(&f.0.join("capturing/pawn.json")).unwrap();
            assert_eq!(c.scale, Vector3::ONE);
        }
    }

    #[test]
    fn a_file_for_each_look_and_side() {
        // 12, 18 and 36 files.
        let sides = ["White", "Black"];
        let twelve: Vec<_> = sides
            .iter()
            .flat_map(|s| six(&format!("normal/{s}*.glb")))
            .collect();
        let f = folder("twelve", &twelve);
        fill(&f.0).unwrap();
        assert_complete(&f.0);
        assert_eq!(
            mesh_of(&f.0, Look::Captured, Color::Black),
            "normal/BlackPawn.glb"
        );

        let flat: Vec<_> = LOOKS
            .iter()
            .flat_map(|l| six(&format!("*_{l}.glb")))
            .collect();
        let f = folder("eighteen", &flat);
        fill(&f.0).unwrap();
        assert_complete(&f.0);
        // They moved to their folders, so they need no placeholders.
        for look in LOOKS {
            assert!(f.0.join(look).join("pawn.glb").is_file());
            assert!(!f.0.join(look).join("pawn.json").exists());
        }
        let all: Vec<_> = LOOKS
            .iter()
            .flat_map(|l| sides.map(|s| six(&format!("{l}/{s} *.glb"))))
            .flatten()
            .collect();
        let f = folder("thirty-six", &all);
        assert_eq!(fill(&f.0).unwrap().new.len(), 37);
        assert_complete(&f.0);
        assert_eq!(
            mesh_of(&f.0, Look::Capturing, Color::Black),
            "capturing/Black Pawn.glb"
        );
    }

    #[test]
    fn good_names_need_only_the_manifest() {
        let all: Vec<_> = LOOKS
            .iter()
            .flat_map(|l| ["White", "Black"].map(|s| six(&format!("{l}/{s}-*.glb"))))
            .flatten()
            .collect();
        // Not real meshes: it must not open them.
        let names: Vec<&str> = all.iter().map(String::as_str).collect();
        let f = Folder::new("good-names", &names);
        assert_eq!(fill(&f.0).unwrap().new, [f.0.join(MANIFEST)]);
        assert_complete(&f.0);
        // They are modeled with the front to the viewer.
        let json = manifest(&f.0);
        for piece in sets::all_pieces() {
            let name = &sets::names(piece)[0];
            let turn = if piece.color == Color::White { 180 } else { 0 };
            assert_eq!(json["turn"][name], json!([0, turn, 0]), "{name}");
            assert_eq!(json["turn-captured"][name], json!([0, 180, 0]), "{name}");
        }
    }

    #[test]
    fn keeps_the_files_and_the_size_of_a_person() {
        let mut files = six("normal/*.glb");
        files[0] = "normal/big one.glb".into();
        let f = folder("keeps", &files);
        let mine = "{ \"mesh\": \"normal/big one.glb\", \"scale\": 0.5, \"rotate\": [0, 90, 0], \"move\": [0, 0.1, 0] }";
        std::fs::write(f.0.join("normal/pawn.json"), mine).unwrap();
        std::fs::write(f.0.join(MANIFEST), "{ \"turn\": {} }").unwrap();
        fill(&f.0).unwrap();
        assert_complete(&f.0);
        let read = |file: &str| std::fs::read_to_string(f.0.join(file)).unwrap();
        assert_eq!(read("normal/pawn.json"), mine);
        assert_eq!(read(MANIFEST), "{ \"turn\": {} }");
        let (_, c) = placeholder(&f.0.join("capturing/pawn.json")).unwrap();
        assert_eq!(c.scale, Vector3::ONE * 0.5);
        // It also lies on the floor.
        let (_, c) = placeholder(&f.0.join("captured/pawn.json")).unwrap();
        let points = glb::points(&box_glb()).unwrap();
        let low = points.iter().map(|p| (c.turn * (*p * c.scale) + c.shift).y);
        assert!(low.fold(1.0, f32::min).abs() < 1e-3);
    }

    #[test]
    fn writes_nothing_if_it_does_not_know() {
        let f = folder("no-king", &six("normal/*.glb")[..5]);
        let e = fill(&f.0).unwrap_err();
        assert!(e.contains("white-king") && !e.contains("queen"), "{e}");
        assert!(!f.0.join("captured").exists() && !f.0.join(MANIFEST).exists());

        let mut files = six("normal/White*.glb");
        files.extend(six("normal/Black*.glb"));
        files.push("normal/White Pawn 2.glb".into());
        let f = folder("two", &files);
        let e = fill(&f.0).unwrap_err();
        assert!(
            e.contains("WhitePawn.glb") && e.contains("White Pawn 2.glb"),
            "{e}"
        );
        assert!(!f.0.join(MANIFEST).exists());
    }

    #[test]
    fn five_files_with_numbers() {
        let files: Vec<String> = ["White", "Black"]
            .iter()
            .flat_map(|s| (8..=12).map(move |n| format!("{s}-Pieces-{n}.glb")))
            .collect();
        let f = folder("numbers", &files);
        let done = fill(&f.0).unwrap();
        assert_complete(&f.0);
        let to = |from: &str| {
            let found = done.moved.iter().find(|m| m.0 == from);
            found.map(|m| m.1.clone()).unwrap()
        };
        assert_eq!(done.moved.len(), 10);
        // 10 comes after 9.
        assert_eq!(to("White-Pieces-8.glb"), "normal/white-queen.glb");
        assert_eq!(to("White-Pieces-9.glb"), "normal/white-rook.glb");
        assert_eq!(to("Black-Pieces-10.glb"), "normal/black-bishop.glb");
        assert_eq!(to("Black-Pieces-12.glb"), "normal/black-pawn.glb");
        // The king is a larger queen. Its size is only in the manifest.
        let json = manifest(&f.0);
        assert_eq!(json["size"]["black-king"], 1.2);
        assert_eq!(json["size"]["black-queen"], 1);
        assert_eq!(json["size-captured"]["black-king"], 1);
        for look in LOOKS {
            let king = f.0.join(look).join("black-king.json");
            let (mesh, c) = placeholder(&king).unwrap();
            assert_eq!(mesh, "normal/black-queen.glb");
            assert_eq!(c.scale, Vector3::ONE);
            if look == "captured" {
                assert!((c.shift - Vector3::new(0.0, 0.2, 0.5)).length() < 1e-3);
            }
        }
    }

    #[test]
    fn moves_nothing_if_it_does_not_know() {
        let mut files: Vec<String> = (1..=4).map(|n| format!("White {n}.glb")).collect();
        let f = folder("four", &files);
        assert!(fill(&f.0).unwrap_err().contains("5 or 6"));
        // One side is not there.
        files.push("White 5.glb".into());
        let f = folder("one-side", &files);
        assert!(fill(&f.0).unwrap_err().contains("black-king"));
        assert!(files.iter().all(|x| f.0.join(x).is_file()));
        assert!(!f.0.join("normal").exists());
        // A mesh that cannot lie down.
        let f = folder("bad-mesh", &six("*.glb"));
        std::fs::write(f.0.join("Rook.glb"), "no mesh").unwrap();
        assert!(fill(&f.0).unwrap_err().contains("Rook.glb"));
        assert!(f.0.join("Pawn.glb").is_file() && !f.0.join("normal").exists());
    }
}
