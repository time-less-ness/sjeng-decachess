//! How good a position is, in hundredths of a pawn.
//!
//! The terms and tables come from Sjeng's evaluation for normal chess, which
//! was for 10x10. Here they stretch to the board size.

use crate::geometry::Geometry;
use crate::{Color, Kind, Position, Sq};

/// Position tables for 10 ranks, from the side's own first rank, and for
/// files a to e. Files f to j are the mirror image.
type Table10 = [[i16; 5]; 10];

#[rustfmt::skip]
const PAWN: Table10 = [
    [ 0,  0,  0,  0,  0],
    [12, 18, 22, 27, 32],
    [11, 12, 18, 25, 40],
    [ 8, 10, 12, 24, 35],
    [ 4,  6,  8, 12, 28],
    [ 2,  4,  6,  8, 16],
    [ 0,  0,  0,  7, 10],
    [ 0,  0,  0,  0,  4],
    [ 0,  0, 20, 30, 30],
    [ 0,  0,  0,  0,  0],
];
#[rustfmt::skip]
const KNIGHT: Table10 = [
    [-20, -10, -10, -10, -10],
    [-10,   3,   0,   3,   3],
    [-10,   3,   5,   5,   5],
    [-10,   5,   5,  10,  10],
    [-10,   5,   5,  10,  12],
    [-10,   5,   5,  10,  12],
    [-10,   5,   5,  10,  10],
    [-10,   3,   5,   5,   5],
    [-10,   3,   0,   3,   3],
    [-20, -10, -10, -10, -10],
];
#[rustfmt::skip]
const BISHOP: Table10 = [
    [-2, -2, -2, -2, -2],
    [-2, 10,  5,  5,  5],
    [-2,  3,  5,  5,  5],
    [-2,  3, 15, 10,  8],
    [-2,  2, 10,  8,  6],
    [-2,  2, 10,  8,  6],
    [-2,  3, 15, 10,  8],
    [-2,  3,  5,  5,  8],
    [-2, 10,  5,  5,  5],
    [-2, -2, -2, -2, -2],
];
#[rustfmt::skip]
const KING: Table10 = [
    [-30, -30,   7,   4,   0],
    [-20, -20, -20, -10, -10],
    [-30, -30, -30, -30, -20],
    [-15, -15, -18, -18, -30],
    [-18, -18, -20, -20, -20],
    [-20, -20, -22, -22, -22],
    [-25, -25, -35, -35, -35],
    [-35, -35, -45, -45, -45],
    [-45, -45, -55, -55, -55],
    [-50, -50, -60, -60, -60],
];
#[rustfmt::skip]
const KING_END: Table10 = [
    [-5, -3, -1,  0,  0],
    [-3,  5,  5,  5,  5],
    [-1,  5, 10, 10, 10],
    [ 0,  5, 10, 25, 25],
    [ 0,  5, 10, 25, 30],
    [ 0,  5, 10, 25, 30],
    [ 0,  5, 10, 25, 25],
    [-1,  5, 10, 10, 10],
    [-3,  5,  5,  5,  5],
    [-5, -3, -1,  0,  0],
];

/// Many queens on a large board must not look like a mate.
const MOST: i32 = 30_000;

/// For a piece 1, 2, 3, 4 squares from the enemy king.
const NEAR_KING: [[i32; 4]; 6] = [
    [15, 10, 7, 2],
    [14, 9, 6, 1],
    [12, 7, 5, 0],
    [10, 6, 4, 2],
    [16, 12, 7, 2],
    [0; 4],
];

/// For a passed pawn 1, 2, ... moves from the last rank.
const PASSED: [i32; 7] = [130, 80, 50, 32, 22, 16, 12];

/// The numbers that self-play can tune (`examples/selfplay.rs`). In matches,
/// a bonus for pawns before the king and for two bishops did not help.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EvalParams {
    /// How much the value of bishop, rook and queen follows the number of
    /// squares that they reach on an empty board. 0: the same value on all boards.
    pub slider_growth: f32,
    /// The same for the knight. It never reaches more than 8 squares, but on a
    /// large board fewer squares are near an edge.
    pub knight_growth: f32,
    /// The usual values are right on a board with this many files and ranks.
    pub usual_size: i32,
    /// For each square a bishop, rook or queen can go to.
    pub mobility: i32,
}

impl Default for EvalParams {
    fn default() -> Self {
        Self {
            slider_growth: 1.0,
            knight_growth: 0.0,
            usual_size: 8,
            mobility: 2,
        }
    }
}

/// The evaluation for one board size.
pub struct Eval {
    params: EvalParams,
    /// The piece values on this board, in the order of `Kind`.
    pub values: [i32; 6],
    /// Value and position together: [kind][square], from white's side.
    middle: [Vec<i16>; 6],
    end: [Vec<i16>; 6],
    /// The square seen from the other side.
    flip: Vec<Sq>,
    /// The pieces of the usual 16 men, without pawns, both sides.
    full: i32,
}

impl Eval {
    pub fn new(geo: &Geometry, params: EvalParams) -> Self {
        let size = geo.size();
        let (files, ranks) = (size.files() as i32, size.ranks() as i32);
        let grow = |kind, value: f32| {
            let here = open_mobility(files, ranks, kind);
            let usual = open_mobility(params.usual_size, params.usual_size, kind);
            let growth = match kind {
                Kind::Knight => params.knight_growth,
                _ => params.slider_growth,
            };
            (value * (here / usual).powf(growth)).round() as i32
        };
        let values = [
            100,
            grow(Kind::Knight, 310.0),
            grow(Kind::Bishop, 325.0),
            grow(Kind::Rook, 500.0),
            grow(Kind::Queen, 900.0),
            0,
        ];
        // `home`: the rank for the first row of the table. All ranks behind it are the same.
        let table_from = |home: u8, kind: Kind, t: &Table10| {
            let mut v = vec![0i16; geo.cells()];
            for sq in geo.squares() {
                let rank = geo.rank(sq).saturating_sub(home);
                v[sq as usize] = values[kind as usize] as i16
                    + stretch(t, geo.file(sq), rank, size.files(), size.ranks() - home);
            }
            v
        };
        let table = |kind, t: &Table10| table_from(0, kind, t);
        // Pawns, and the king before the endgame, look at their own start place, not at the
        // edge of the board: else a king that starts far forward walks back.
        let home = geo.home_rank(Color::White);
        let zero = [[0; 5]; 10];
        let mut flip = vec![0; geo.cells()];
        for sq in geo.squares() {
            flip[sq as usize] = geo.sq(geo.file(sq), size.ranks() - 1 - geo.rank(sq));
        }
        let kinds = |pawn, king| {
            [
                table_from(home, Kind::Pawn, pawn),
                table(Kind::Knight, &KNIGHT),
                table(Kind::Bishop, &BISHOP),
                table(Kind::Rook, &zero),
                table(Kind::Queen, &zero),
                king,
            ]
        };
        Self {
            params,
            values,
            middle: kinds(&PAWN, table_from(home, Kind::King, &KING)),
            end: kinds(&zero, table(Kind::King, &KING_END)),
            flip,
            full: 2 * (2 * (values[1] + values[2] + values[3]) + values[4]),
        }
    }

    /// The score for the side to move.
    pub fn score(&self, pos: &Position) -> i32 {
        let geo = pos.geometry();
        // Pawns on each file, with an empty file at both sides.
        let mut pawns = [[0i32; 28]; 2];
        // The rank of the pawn nearest to its own side, from that side.
        let mut rear = [[u8::MAX; 28]; 2];
        let last = geo.size().ranks() - 1;
        for color in [Color::White, Color::Black] {
            for &sq in pos.pieces(color) {
                if pos.at(sq).is_some_and(|p| p.kind == Kind::Pawn) {
                    let file = geo.file(sq) as usize + 1;
                    let rank = from_side(color, geo.rank(sq), last);
                    pawns[color as usize][file] += 1;
                    let r = &mut rear[color as usize][file];
                    *r = (*r).min(rank);
                }
            }
        }

        let (mut middle, mut end, mut heavy) = (0, 0, 0);
        let mut men = [0; 2];
        for color in [Color::White, Color::Black] {
            let (me, foe) = (color as usize, color.other() as usize);
            let sign = 1 - 2 * me as i32;
            let foe_king = pos.king(color.other());
            let (mut m, mut e) = (0, 0);
            for &sq in pos.pieces(color) {
                let kind = pos.at(sq).expect("a piece").kind;
                let k = kind as usize;
                let seen = match color {
                    Color::White => sq,
                    Color::Black => self.flip[sq as usize],
                } as usize;
                m += self.middle[k][seen] as i32;
                e += self.end[k][seen] as i32;
                let near = distance(geo, sq, foe_king) as usize;
                if near <= 4 {
                    m += NEAR_KING[k][near - 1];
                }
                if kind != Kind::Pawn {
                    men[me] += self.values[k];
                }
                let file = geo.file(sq) as usize + 1;
                match kind {
                    Kind::Pawn => {
                        let rank = from_side(color, geo.rank(sq), last);
                        let (own, other) = (&pawns[me], &pawns[foe]);
                        let isolated = own[file - 1] + own[file + 1] == 0;
                        let backward = rear[me][file - 1].min(rear[me][file + 1]) > rank;
                        let mut p = 0;
                        if isolated {
                            p -= 13;
                        } else if backward {
                            p -= 5;
                        }
                        if other[file] == 0 && (isolated || backward) {
                            p -= 6;
                        }
                        if own[file] > 1 {
                            p -= 6;
                        }
                        m += p;
                        e += p;
                        // No enemy pawn in front, on this file or beside it.
                        let free = (file - 1..=file + 1)
                            .all(|f| other[f] == 0 || last - rear[foe][f] <= rank);
                        if free {
                            let left = (last - rank) as usize;
                            let bonus = PASSED[left.min(PASSED.len()) - 1];
                            m += bonus / 2;
                            e += bonus + if isolated { 0 } else { bonus / 4 };
                        }
                    }
                    Kind::Bishop | Kind::Queen | Kind::Rook => {
                        if kind == Kind::Rook && pawns[me][file] == 0 {
                            let open = pawns[foe][file] == 0;
                            m += if open { 12 } else { 6 };
                        }
                        let moves = pos.reach(sq, kind) as i32;
                        // A queen moves a lot anyway, and not early.
                        let w = self.params.mobility * if kind == Kind::Queen { 1 } else { 2 };
                        m += moves * w / 2;
                        e += moves * w / 2;
                    }
                    Kind::Knight | Kind::King => {}
                }
            }
            heavy += men[me];
            middle += sign * m;
            end += sign * e;
        }

        // Against a king that is alone: push it to the edge, and come near.
        for color in [Color::White, Color::Black] {
            let foe = color.other();
            if pos.pieces(foe).len() == 1 && men[color as usize] >= self.values[Kind::Rook as usize]
            {
                let sign = 1 - 2 * color as i32;
                let king = pos.king(foe);
                let edge = |v: u8, n: u8| v.min(n - 1 - v) as i32;
                let edges = edge(geo.file(king), geo.size().files())
                    + edge(geo.rank(king), geo.size().ranks());
                let apart = distance(geo, king, pos.king(color)) as i32;
                end += sign * (400 - 12 * edges - 8 * apart);
            }
        }

        let phase = heavy.min(self.full);
        // 64 bits: many queens on a large board are too much for 32.
        let part = |score: i32, weight: i32| score as i64 * weight as i64;
        let score = (part(middle, phase) + part(end, self.full - phase)) / self.full as i64;
        let score = score.clamp(-MOST as i64, MOST as i64) as i32;
        match pos.side() {
            Color::White => score,
            Color::Black => -score,
        }
    }
}

fn from_side(color: Color, rank: u8, last: u8) -> u8 {
    match color {
        Color::White => rank,
        Color::Black => last - rank,
    }
}

/// In king moves.
fn distance(geo: &Geometry, a: Sq, b: Sq) -> u8 {
    let files = geo.file(a).abs_diff(geo.file(b));
    files.max(geo.rank(a).abs_diff(geo.rank(b)))
}

/// The mean number of squares that a piece reaches on an empty board.
fn open_mobility(files: i32, ranks: i32, kind: Kind) -> f32 {
    if kind == Kind::Knight {
        let jumps = |a: i32, b: i32| 4 * (files - a) * (ranks - b);
        return (jumps(1, 2) + jumps(2, 1)) as f32 / (files * ranks) as f32;
    }
    let mut n = 0;
    for f in 0..files {
        for r in 0..ranks {
            let (left, right, down, up) = (f, files - 1 - f, r, ranks - 1 - r);
            if kind != Kind::Bishop {
                n += left + right + down + up;
            }
            if kind != Kind::Rook {
                n += left.min(down) + left.min(up) + right.min(down) + right.min(up);
            }
        }
    }
    n as f32 / (files * ranks) as f32
}

/// The table value at a square of a board of any size, between the nearest four.
fn stretch(t: &Table10, file: u8, rank: u8, files: u8, ranks: u8) -> i16 {
    let edge = file.min(files - 1 - file) as f32;
    let x = edge * 4.0 / (files / 2 - 1) as f32;
    let y = rank as f32 * 9.0 / (ranks - 1) as f32;
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(4), (y0 + 1).min(9));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let row = |y: usize| t[y][x0] as f32 * (1.0 - fx) + t[y][x1] as f32 * fx;
    (row(y0) * (1.0 - fy) + row(y1) * fy).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(fen: &str) -> i32 {
        let pos = Position::from_fen(fen).unwrap();
        Eval::new(pos.geometry(), EvalParams::default()).score(&pos)
    }

    #[test]
    fn table_is_the_same_on_10x10() {
        for r in 0..10 {
            for f in 0..10 {
                let want = PAWN[r as usize][f.min(9 - f) as usize];
                assert_eq!(stretch(&PAWN, f, r, 10, 10), want);
            }
        }
    }

    #[test]
    fn start_is_equal_on_all_sizes() {
        for files in (8..=26).step_by(2) {
            for ranks in 8..=26 {
                let size = crate::BoardSize::new(files, ranks).unwrap();
                for setup in crate::Setup::ALL {
                    for forward in crate::Forward::ALL {
                        let pos = Position::with(size, setup, forward);
                        let eval = Eval::new(pos.geometry(), EvalParams::default());
                        assert_eq!(eval.score(&pos), 0, "{size} {setup:?} {forward:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn values_follow_the_squares_a_piece_reaches() {
        assert_eq!(open_mobility(8, 8, Kind::Knight), 5.25);
        assert_eq!(open_mobility(8, 8, Kind::Bishop), 8.75);
        assert_eq!(open_mobility(8, 8, Kind::Rook), 14.0);
        let values = |n| {
            let geo = Geometry::new(crate::BoardSize::new(n, n).unwrap(), 0);
            Eval::new(&geo, EvalParams::default()).values
        };
        // The larger the board, the more a bishop is worth than a knight.
        let mut last = 0;
        for n in (8..=26).step_by(2) {
            let v = values(n);
            println!("{n}x{n} {v:?}");
            let gap = v[Kind::Bishop as usize] - v[Kind::Knight as usize];
            assert!(gap > last, "{n}: {v:?}");
            last = gap;
        }
    }

    #[test]
    fn many_queens_are_not_a_mate() {
        let row = "Q".repeat(26);
        let fen = format!(
            "26/{}{row}/{row}/K25 b - - 0 1",
            "26/".repeat(4) + "25k/" + &"26/".repeat(17)
        );
        assert_eq!(eval(&fen), -MOST);
    }

    #[test]
    fn colours_are_equal() {
        // The same position with the colours changed.
        let a = eval("4k3/1p3ppp/2n2q2/3P4/8/2N1B3/PP3PPP/R3K3 w - - 0 1");
        let b = eval("r3k3/pp3ppp/2n1b3/8/3p4/2N2Q2/1P3PPP/4K3 b - - 0 1");
        assert_eq!(a, b);
    }

    #[test]
    fn a_free_pawn_is_better() {
        let free = eval("4k3/8/8/3P4/8/8/p7/4K3 w - - 0 1");
        let held = eval("4k3/3p4/8/3P4/8/8/8/4K3 w - - 0 1");
        assert!(eval("4k3/8/8/3P4/8/8/8/4K3 w - - 0 1") > held + 100);
        assert!(free < 0);
    }
}
