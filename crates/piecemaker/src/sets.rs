//! Finds the piece sets on the disk. A set is a folder with a file `pieces.json`, or with
//! meshes: then fill.rs can write that file.
//! The README tells what is in it.

use std::path::{Path, PathBuf};

use chesscore::{Color, Kind, Piece};

use crate::fill;

/// The folder with all sets.
pub const FOLDER: &str = "PieceAssets";
pub const MANIFEST: &str = "pieces.json";
/// Some programs unzip into a new folder, so a set can be deeper.
const DEEPEST: usize = 3;

/// How a piece looks. Each look has its own folder in the set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Normal,
    /// It has just taken another piece.
    Capturing,
    /// It lies beside the board.
    Captured,
}

impl Look {
    pub const ALL: [Look; 3] = [Look::Normal, Look::Capturing, Look::Captured];

    pub fn folder(self) -> &'static str {
        match self {
            Look::Normal => "normal",
            Look::Capturing => "capturing",
            Look::Captured => "captured",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The name of the folder.
    pub name: String,
    pub path: PathBuf,
}

/// All sets in these folders, by name. Of two sets with one name, only the first.
pub fn find(folders: &[PathBuf]) -> Vec<Place> {
    let mut all: Vec<Place> = vec![];
    for folder in folders {
        look_in(folder, DEEPEST, &mut all);
    }
    all.sort_by_key(|p| p.name.to_lowercase());
    all.dedup_by(|b, a| a.name == b.name);
    all
}

fn look_in(folder: &Path, deep: usize, all: &mut Vec<Place>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        // macOS puts "__MACOSX" in its ZIP files.
        if name.starts_with(['.', '_']) || !path.is_dir() {
            continue;
        }
        if path.join(MANIFEST).is_file() || fill::has_meshes(&path) {
            let name = name.into_owned();
            all.push(Place { name, path });
        } else if deep > 1 {
            look_in(&path, deep - 1, all);
        }
    }
}

/// "white-knight" and "knight": the names of a piece in a set, best one first.
pub fn names(piece: Piece) -> [String; 2] {
    let kind = format!("{:?}", piece.kind).to_lowercase();
    let side = match piece.color {
        Color::White => "white",
        Color::Black => "black",
    };
    [format!("{side}-{kind}"), kind]
}

/// The mesh or the placeholder with this name. "White-Pawn.glb" is also good for "white-pawn".
pub fn with_name(folder: &Path, name: &str) -> Option<PathBuf> {
    let wanted = ["glb", "json"].map(|end| format!("{name}.{end}"));
    let exact = wanted.iter().map(|w| folder.join(w)).find(|f| f.is_file());
    exact.or_else(|| {
        let entries = std::fs::read_dir(folder).ok()?;
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        wanted.iter().find_map(|w| {
            let same = |f: &&PathBuf| {
                let name = f.file_name().unwrap_or_default().to_string_lossy();
                name.to_lowercase() == *w && f.is_file()
            };
            files.iter().find(same).cloned()
        })
    })
}

/// The file for a look of a piece: a mesh (.glb), or a placeholder (.json) that uses another.
pub fn file(set: &Path, look: Look, piece: Piece) -> Result<PathBuf, String> {
    let folder = set.join(look.folder());
    let names = names(piece);
    let found = names.iter().find_map(|name| with_name(&folder, name));
    found.ok_or_else(|| {
        let files = names
            .iter()
            .flat_map(|name| ["glb", "json"].map(|end| folder.join(format!("{name}.{end}"))));
        let all: Vec<_> = files.map(|f| f.display().to_string()).collect();
        format!("the set needs one of these files: {}", all.join(", "))
    })
}

pub fn all_pieces() -> impl Iterator<Item = Piece> {
    [Color::White, Color::Black]
        .into_iter()
        .flat_map(|c| Kind::ALL.map(|k| Piece::new(c, k)))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder with these empty files. It is deleted at the end.
    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str, files: &[&str]) -> Self {
            let root = std::env::temp_dir().join(format!("chess-{name}-{}", std::process::id()));
            for f in files {
                let f = root.join(f);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, "").unwrap();
            }
            Self(root)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_sets_also_in_a_folder_from_a_zip() {
        let f = Folder::new(
            "find",
            &[
                "Wood/pieces.json",
                "New/normal/White-Pawn.glb",
                "Photos/pawn.jpg",
                "ChessPieces/Round/pieces.json",
                "ChessPieces/__MACOSX/Round/pieces.json",
                "Other/readme.txt",
                "Zoo/Round/pieces.json",
            ],
        );
        let all = find(&[f.0.clone(), f.0.join("nothing")]);
        let names: Vec<_> = all.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["New", "Round", "Wood"]);
        assert_eq!(all[1].path, f.0.join("ChessPieces/Round"));
    }

    #[test]
    fn the_side_and_a_mesh_go_first() {
        let f = Folder::new(
            "file",
            &[
                "normal/pawn.glb",
                "normal/pawn.json",
                "normal/white-pawn.json",
            ],
        );
        let find = |look, color| file(&f.0, look, Piece::new(color, Kind::Pawn));
        let end = |r: Result<PathBuf, String>| {
            r.unwrap()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(end(find(Look::Normal, Color::White)), "white-pawn.json");
        assert_eq!(end(find(Look::Normal, Color::Black)), "pawn.glb");
        let e = find(Look::Captured, Color::Black).unwrap_err();
        assert!(e.contains("black-pawn.glb") && e.contains("pawn.json"));
    }
}
