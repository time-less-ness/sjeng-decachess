//! Makes the piece sets "Round" and "Sharp". The README tells what is in a piece set.
//!
//!     piecemaker PieceAssets
//!
//! Or completes a set that has only meshes:
//!
//!     piecemaker --complete "PieceAssets/My Set"

use std::path::Path;

use chesscore::Kind;
use piecemaker::shapes::{self, Set};
use piecemaker::{fill, glb, lying};

/// Capturing: the same piece, but larger.
const CAPTURING: f32 = 1.1;

/// Degrees around the up axis. As in the old pictures: in the classic view a white knight
/// looks to the left and a black one to the viewer.
fn turn(kind: Kind, black: bool) -> f32 {
    match kind {
        // These have the same shape on all four sides, along the files and ranks.
        Kind::King | Kind::Rook => 0.0,
        Kind::Queen => 143.0,
        _ if black => 143.0,
        _ => 53.0,
    }
}

fn name(kind: Kind) -> String {
    format!("{kind:?}").to_lowercase()
}

fn write(set: Set, out: &Path) -> std::io::Result<()> {
    for look in ["normal", "capturing", "captured"] {
        std::fs::create_dir_all(out.join(look))?;
    }
    let shapes = std::thread::scope(|s| {
        let all = Kind::ALL.map(|kind| s.spawn(move || shapes::mesh(set, kind)));
        all.map(|t| t.join().expect("a shape"))
    });
    for (kind, shape) in Kind::ALL.into_iter().zip(&shapes) {
        let name = name(kind);
        let file = |look: &str, end: &str| out.join(look).join(format!("{name}.{end}"));
        let glb = glb::glb(&name, shape, shapes::height(set, kind));
        std::fs::write(file("normal", "glb"), glb)?;
        std::fs::write(
            file("capturing", "json"),
            format!("{{ \"mesh\": \"normal/{name}.glb\", \"scale\": {CAPTURING} }}\n"),
        )?;
        let l = lying::lying(&shape.points);
        let list = |v: godot::builtin::Vector3| format!("[{:.4}, {:.4}, {:.4}]", v.x, v.y, v.z);
        std::fs::write(
            file("captured", "json"),
            format!(
                "{{ \"mesh\": \"normal/{name}.glb\", \"rotate\": {}, \"move\": {} }}\n",
                list(l.rotate),
                list(l.shift)
            ),
        )?;
    }
    let turns: Vec<String> = [("white", false), ("black", true)]
        .into_iter()
        .flat_map(|(side, black)| {
            Kind::ALL.map(|k| format!("    \"{side}-{}\": {}", name(k), turn(k, black)))
        })
        .collect();
    // Last: this file tells the game that the set is there.
    std::fs::write(
        out.join("pieces.json"),
        format!("{{\n  \"turn\": {{\n{}\n  }}\n}}\n", turns.join(",\n")),
    )
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = match &args[..] {
        [word, set] if word == "--complete" => return complete(Path::new(set)),
        [out] if !out.starts_with('-') => out,
        _ => {
            eprintln!("usage: piecemaker FOLDER, or piecemaker --complete SET");
            std::process::exit(2);
        }
    };
    for set in Set::ALL {
        let out = Path::new(&out).join(format!("{set:?}"));
        if let Err(e) = write(set, &out) {
            eprintln!("{}: {e}", out.display());
            std::process::exit(1);
        }
    }
}

fn complete(set: &Path) {
    match fill::fill(set) {
        Ok(done) if done.is_empty() => println!("{}: complete, nothing to do", set.display()),
        Ok(done) => {
            for (from, to) in &done.moved {
                println!("moved: {from} -> {to}");
            }
            for file in &done.new {
                println!("new: {}", file.display());
            }
        }
        Err(e) => {
            eprintln!("{}: {e}", set.display());
            std::process::exit(1);
        }
    }
}
