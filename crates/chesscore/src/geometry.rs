use crate::{BoardSize, Color, Kind, Piece};

/// A cell of the board array. The array has a border two cells wide, so that
/// no step of a knight can leave it. 0 is always in the border.
pub type Sq = u16;

const BORDER: usize = 2;

/// All that stays the same in a game: steps in the array, hash keys, and the start ranks.
#[derive(Debug)]
pub struct Geometry {
    size: BoardSize,
    /// The number of ranks behind the pieces at the start.
    behind: u8,
    stride: usize,
    pub(crate) knight: [i16; 8],
    /// The first four are diagonal, the last four straight.
    pub(crate) king: [i16; 8],
    piece_keys: Vec<u64>,
    ep_keys: Vec<u64>,
    pub(crate) castling_keys: [u64; 16],
    pub(crate) side_key: u64,
}

impl Geometry {
    pub fn new(size: BoardSize, behind: u8) -> Self {
        let stride = size.files() as usize + 2 * BORDER;
        let cells = stride * (size.ranks() as usize + 2 * BORDER);
        let s = stride as i16;
        // The keys must never change: an opening book on disk will use them.
        let mut state = 0x5EED_u64 << 16 | (size.files() as u64) << 8 | size.ranks() as u64;
        let mut key = || splitmix64(&mut state);
        Self {
            size,
            behind,
            stride,
            knight: [
                2 * s + 1,
                2 * s - 1,
                s + 2,
                s - 2,
                -s + 2,
                -s - 2,
                -2 * s + 1,
                -2 * s - 1,
            ],
            king: [s + 1, s - 1, -s + 1, -s - 1, s, 1, -1, -s],
            piece_keys: (0..12 * cells).map(|_| key()).collect(),
            ep_keys: (0..cells).map(|_| key()).collect(),
            castling_keys: std::array::from_fn(|_| key()),
            side_key: key(),
        }
    }

    pub fn size(&self) -> BoardSize {
        self.size
    }

    /// The length of the board array, border included.
    pub fn cells(&self) -> usize {
        self.ep_keys.len()
    }

    /// File and rank start at 0.
    pub fn sq(&self, file: u8, rank: u8) -> Sq {
        debug_assert!(file < self.size.files() && rank < self.size.ranks());
        ((rank as usize + BORDER) * self.stride + file as usize + BORDER) as Sq
    }

    pub fn file(&self, sq: Sq) -> u8 {
        (sq as usize % self.stride - BORDER) as u8
    }

    pub fn rank(&self, sq: Sq) -> u8 {
        (sq as usize / self.stride - BORDER) as u8
    }

    /// All squares: a1, b1, ... then rank 2.
    pub fn squares(&self) -> impl Iterator<Item = Sq> + '_ {
        (0..self.size.ranks()).flat_map(move |r| (0..self.size.files()).map(move |f| self.sq(f, r)))
    }

    /// One step ahead for a pawn.
    pub(crate) fn forward(&self, color: Color) -> i16 {
        match color {
            Color::White => self.stride as i16,
            Color::Black => -(self.stride as i16),
        }
    }

    pub(crate) fn slides(&self, kind: Kind) -> &[i16] {
        match kind {
            Kind::Bishop => &self.king[..4],
            Kind::Rook => &self.king[4..],
            Kind::Queen => &self.king,
            _ => &[],
        }
    }

    pub(crate) fn piece_key(&self, piece: Piece, sq: Sq) -> u64 {
        self.piece_keys[piece.index() * self.cells() + sq as usize]
    }

    pub(crate) fn ep_key(&self, pawn: Sq) -> u64 {
        self.ep_keys[pawn as usize]
    }

    // The start places that castling needs. They are the same in all setups.

    pub fn home_rank(&self, color: Color) -> u8 {
        match color {
            Color::White => self.behind,
            Color::Black => self.size.ranks() - 1 - self.behind,
        }
    }

    pub fn pawn_rank(&self, color: Color) -> u8 {
        match color {
            Color::White => self.home_rank(color) + 1,
            Color::Black => self.home_rank(color) - 1,
        }
    }

    /// The edge of the board, where a pawn of this colour promotes.
    pub fn last_rank(&self, color: Color) -> u8 {
        match color {
            Color::White => self.size.ranks() - 1,
            Color::Black => 0,
        }
    }

    pub fn king_home(&self, color: Color) -> Sq {
        self.sq(self.size.files() / 2, self.home_rank(color))
    }

    pub fn rook_home(&self, color: Color, king_side: bool) -> Sq {
        let king = self.king_home(color);
        if king_side {
            king + 3
        } else {
            king - 4
        }
    }
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

pub(crate) fn step(sq: Sq, d: i16) -> Sq {
    sq.wrapping_add_signed(d)
}
