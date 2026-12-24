//! The captured pieces lie beside the board, at the right hand of the player who took them.
//! They are in line, but not quite. No Godot nodes here.

use chesscore::{BoardSize, Color, Forward, Piece, Setup};
use godot::builtin::Vector3;

use crate::board::{FRAME, THICKNESS};

/// One line of pieces takes this much room beside the board.
const DEPTH: f32 = 1.35;
/// From piece to piece, at least. All 15 pieces of an 8x8 board fit in one line.
const STEP: f32 = 0.64;
/// The largest error of a place, and of the turn (degrees).
const ASIDE: f32 = 0.05;
const AHEAD: f32 = 0.08;
const TURN: f32 = 11.0;

/// The length of a line, and how many pieces lie in it.
fn line(size: BoardSize) -> (f32, usize) {
    let length = size.ranks() as f32 + 2.0 * FRAME;
    (length, (length / STEP) as usize)
}

/// The room at each side of the board for all pieces that a player can take.
pub fn room(size: BoardSize, setup: Setup, forward: Forward) -> f32 {
    let files = (0..size.files()).filter(|f| setup.back_rank(size, *f).is_some());
    // A piece and a pawn on each file, and perhaps a knight. But nobody takes the king.
    let most = (2 + forward.has_guard(size) as usize) * files.count() - 1;
    DEPTH * most.div_ceil(line(size).1) as f32
}

/// Where a captured piece lies, and its turn around the up axis in degrees.
/// `slot`: so many pieces of this colour were taken before. `seed`: gives the small errors;
/// the same seed gives the same place.
pub fn place(size: BoardSize, piece: Piece, slot: usize, seed: u64) -> (Vector3, f32) {
    let (length, count) = line(size);
    let (row, slot) = (slot / count, slot % count);
    let x = size.files() as f32 / 2.0 + FRAME + DEPTH * (row as f32 + 0.5);
    // The first one is far from the king of its colour, and the next ones come nearer.
    let z = length / 2.0 - length / count as f32 * (slot as f32 + 0.5);
    let error = |i: u64| noise(seed * 4 + i);
    let (x, z) = (x + AHEAD * error(0), z + ASIDE * error(1));
    // The top points to the board.
    let turn = 90.0 + TURN * error(2);
    // Half a turn around the board for the other colour.
    match piece.color {
        Color::Black => (Vector3::new(x, -THICKNESS, z), turn),
        Color::White => (Vector3::new(-x, -THICKNESS, -z), turn - 180.0),
    }
}

/// -1 to 1.
fn noise(seed: u64) -> f32 {
    let mut x = seed.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use chesscore::Kind;

    fn at(size: &str, color: Color, slot: usize) -> (Vector3, f32) {
        let piece = Piece::new(color, Kind::Pawn);
        place(size.parse().unwrap(), piece, slot, slot as u64)
    }

    #[test]
    fn lie_beside_the_board_with_the_top_to_it() {
        for slot in 0..15 {
            for (color, side) in [(Color::White, -1.0), (Color::Black, 1.0)] {
                let (p, turn) = at("10x10", color, slot);
                let out = p.x * side - 5.0 - FRAME;
                assert!((0.55..DEPTH - 0.55).contains(&out), "{slot}: {out}");
                assert!(p.z.abs() < 5.0 + FRAME);
                // The top of a captured piece points along -z before the turn.
                let top = Vector3::FORWARD.rotated(Vector3::UP, turn.to_radians());
                assert!(top.x * side < -0.9, "{slot}: {top}");
            }
        }
    }

    #[test]
    fn loosely_in_line_and_the_first_is_farthest_from_its_king() {
        // White's king is at +z.
        for (color, king) in [(Color::White, 1.0), (Color::Black, -1.0)] {
            assert!(at("10x10", color, 0).0.z * king < -5.0);
            for slot in 1..15 {
                let (a, b) = (at("10x10", color, slot - 1), at("10x10", color, slot));
                let step = (b.0.z - a.0.z) * king;
                assert!((0.5..0.8).contains(&step), "{slot}: {step}");
                assert!(a.0.x != b.0.x && a.1 != b.1);
            }
        }
    }

    #[test]
    fn there_is_room_for_all() {
        for (size, rows) in [("8x8", 1), ("10x10", 1), ("26x8", 4), ("8x26", 1)] {
            let size: BoardSize = size.parse().unwrap();
            let setup = Setup::for_size(size);
            let room = room(size, setup, Forward::Full);
            assert_eq!(room, DEPTH * rows as f32, "{size}");
        }
        // 77 pieces, 20 in a line.
        let size: BoardSize = "26x12".parse().unwrap();
        let guard = room(size, Setup::Normal, Forward::MediumGuard);
        assert_eq!(guard, DEPTH * 4.0);
        let far = at("26x8", Color::Black, 50).0.x - 13.0 - FRAME;
        assert!(far > 3.0 * DEPTH && far < 4.0 * DEPTH);
    }
}
