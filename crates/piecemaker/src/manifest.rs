//! Writes `pieces.json`: one table for each thing that a person can change, with all pieces in it.
//! The game reads it in pieces.rs of chessview. What is not in the file has its default there.

use chesscore::Piece;
use serde_json::Value;

use crate::sets;

/// The tables, and what the file itself tells about them.
pub const TABLES: [(&str, &str); 7] = [
    ("size", "1 = the size of the mesh, 1.2 = 20% larger. For all looks of the piece"),
    ("size-capturing", "times size, for some seconds after the piece takes another one"),
    ("size-captured", "times size, when the piece lies beside the board"),
    ("turn", "[x, y, z] in degrees. y turns the piece around, x tilts it to the front or back, z to the side"),
    ("turn-captured", "the same, when the piece lies beside the board"),
    ("move", "[x, y, z] in squares, seen by White: x = right, y = up, z = nearer"),
    ("move-captured", "[x, y, z] in squares, when the piece lies beside the board: y = up, z = to its foot"),
];
/// The table with these explanations. The game does not read it.
pub const HELP: &str = "help";

/// One piece. All else gets its default.
pub struct Row {
    pub piece: Piece,
    pub size: f32,
    pub size_capturing: f32,
    pub size_captured: f32,
    /// Degrees around the up axis.
    pub turn: f32,
    pub turn_captured: f32,
}

impl Row {
    pub fn new(piece: Piece, turn: f32) -> Self {
        Self {
            piece,
            size: 1.0,
            size_capturing: 1.0,
            size_captured: 1.0,
            turn,
            turn_captured: 0.0,
        }
    }

    fn value(&self, table: &str) -> String {
        let around = |degrees: f32| format!("[0, {degrees}, 0]");
        match table {
            "size" => self.size.to_string(),
            "size-capturing" => self.size_capturing.to_string(),
            "size-captured" => self.size_captured.to_string(),
            "turn" => around(self.turn),
            "turn-captured" => around(self.turn_captured),
            "move" | "move-captured" => around(0.0),
            _ => unreachable!("not in TABLES: {table}"),
        }
    }
}

/// The text of the file.
pub fn text(rows: &[Row]) -> String {
    let table = |name: &str, lines: Vec<String>| {
        format!("  \"{name}\": {{\n    {}\n  }}", lines.join(",\n    "))
    };
    let help = TABLES.map(|(name, help)| format!("\"{name}\": {}", Value::from(help)));
    let mut all = vec![table(HELP, help.to_vec())];
    for (name, _) in TABLES {
        let line = |r: &Row| format!("\"{}\": {}", sets::names(r.piece)[0], r.value(name));
        all.push(table(name, rows.iter().map(line).collect()));
    }
    format!("{{\n{}\n}}\n", all.join(",\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_all_pieces_in_all_tables() {
        let rows: Vec<Row> = sets::all_pieces().map(|p| Row::new(p, 53.0)).collect();
        let json: Value = serde_json::from_str(&text(&rows)).unwrap();
        assert_eq!(json.as_object().unwrap().len(), TABLES.len() + 1);
        for (name, _) in TABLES {
            assert!(json[HELP][name].is_string());
            assert_eq!(json[name].as_object().unwrap().len(), 12, "{name}");
        }
        assert_eq!(json["size"]["black-king"], 1);
        assert_eq!(json["turn"]["white-pawn"], serde_json::json!([0, 53, 0]));
    }
}
