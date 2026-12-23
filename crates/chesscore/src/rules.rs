use crate::{BoardSize, Kind};

/// The numbers that change with the board size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// The most squares a pawn can go on its first move.
    pub pawn_leap: u8,
    /// Draw after this many moves of each side with no capture and no pawn move.
    pub draw_moves: u16,
}

impl Rules {
    /// Up to 10 ranks: normal chess. Taller boards: longer first pawn moves.
    /// Boards longer than 10: more time to win an endgame.
    pub fn for_size(size: BoardSize) -> Self {
        Self {
            pawn_leap: (size.ranks() / 2).saturating_sub(3).max(2),
            draw_moves: 5 * size.files().max(size.ranks()).max(10) as u16,
        }
    }
}

/// How the pieces stand at the start. The 8 usual pieces are always in the centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    /// The files at the sides are empty.
    Centred,
    /// More pieces and pawns fill the sides.
    Full,
}

impl Setup {
    pub fn for_size(size: BoardSize) -> Self {
        if size.files() >= 12 {
            Self::Full
        } else {
            Self::Centred
        }
    }

    /// The piece on the back rank at `file`. None: empty, and no pawn before it.
    pub fn back_rank(self, size: BoardSize, file: u8) -> Option<Kind> {
        use Kind::*;
        const CENTRE: [Kind; 8] = [Rook, Knight, Bishop, Queen, King, Bishop, Knight, Rook];
        let side = (size.files() - 8) / 2;
        // Both sides are the same: count from the nearest corner.
        let corner = file.min(size.files() - 1 - file);
        if corner >= side {
            return Some(CENTRE[(file - side) as usize]);
        }
        match (self, corner % 3) {
            (Self::Centred, _) => None,
            // Not next to the rook of the centre.
            (Self::Full, 0) if corner + 1 == side => Some(Knight),
            (Self::Full, 0) => Some(Rook),
            (Self::Full, 1) => Some(Knight),
            (Self::Full, _) => Some(Bishop),
        }
    }
}
