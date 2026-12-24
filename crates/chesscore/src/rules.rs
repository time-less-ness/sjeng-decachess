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
    /// Up to 10 ranks: normal chess. Taller boards: longer first pawn moves, but not if the
    /// two sides start near each other.
    /// Boards longer than 10: more time to win an endgame.
    pub fn new(size: BoardSize, forward: Forward) -> Self {
        let ranks = size.ranks() - 2 * forward.behind(size);
        Self {
            pawn_leap: (ranks / 2).saturating_sub(3).max(2),
            draw_moves: 5 * size.files().max(size.ranks()).max(10) as u16,
        }
    }
}

/// How far forward the two sides start on a long board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Forward {
    /// On the first ranks.
    #[default]
    Full,
    /// 4 empty ranks between the pawns, as in normal chess.
    Close,
    /// 6 empty ranks between the pawns.
    Medium,
    /// `Close`, with a row of knights behind the pieces.
    CloseGuard,
    /// `Medium`, with a row of knights behind the pieces.
    MediumGuard,
}

impl Forward {
    pub const ALL: [Self; 5] = [
        Self::Full,
        Self::Close,
        Self::Medium,
        Self::CloseGuard,
        Self::MediumGuard,
    ];
    /// Shorter boards have no room behind the pieces: there, all are as `Full`.
    pub const MIN_RANKS: u8 = 12;

    /// The number of ranks behind the pieces of each side. With an odd number of ranks,
    /// there is one more empty rank between the pawns, so that both sides are equal.
    pub fn behind(self, size: BoardSize) -> u8 {
        let between = match self {
            _ if size.ranks() < Self::MIN_RANKS => return 0,
            Self::Full => return 0,
            Self::Close | Self::CloseGuard => 4,
            Self::Medium | Self::MediumGuard => 6,
        };
        // Each side has a rank of pieces and a rank of pawns.
        (size.ranks() - between - 4) / 2
    }

    /// Is there a row of knights behind the pieces?
    pub fn has_guard(self, size: BoardSize) -> bool {
        matches!(self, Self::CloseGuard | Self::MediumGuard) && self.behind(size) > 0
    }
}

/// How the pieces stand at the start. The 8 usual pieces and their pawns are always in
/// the centre. The setup tells what stands on the files at the sides, always behind pawns:
/// with queens in front, the game starts with a long and dull exchange.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    /// Nothing.
    Centred,
    /// Bishops and rooks.
    Normal,
    /// Queens and rooks.
    Powerful,
    /// Only queens.
    Queens,
}

impl Setup {
    pub const ALL: [Self; 4] = [Self::Normal, Self::Powerful, Self::Queens, Self::Centred];

    pub fn for_size(size: BoardSize) -> Self {
        if size.files() >= 12 {
            Self::Normal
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
        // In turn, from the centre out. No rook is next to the rook of the centre.
        let near = (side - corner) % 2 == 1;
        match self {
            Self::Centred => None,
            Self::Normal => Some(if near { Bishop } else { Rook }),
            Self::Powerful => Some(if near { Queen } else { Rook }),
            Self::Queens => Some(Queen),
        }
    }
}
