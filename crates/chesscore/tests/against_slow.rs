//! Plays random games on many board sizes. After each move, the real rules
//! and the slow ones must agree on the position and on all legal moves.

mod slow;

use std::collections::BTreeSet;

use chesscore::{BoardSize, Forward, Kind, MoveKind, Position, Setup};
use slow::Slow;

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// What the games had in them, to know that the test looked at it.
#[derive(Default, Debug)]
struct Seen {
    castles: u32,
    en_passant: u32,
    promotions: u32,
    checks: u32,
    ends: u32,
}

fn games(start: &Position, seeds: u64, plies: usize) -> Seen {
    games_from(start, Forward::Full, seeds, plies)
}

fn games_from(start: &Position, forward: Forward, seeds: u64, plies: usize) -> Seen {
    let behind = forward.behind(start.size()) as i32;
    let mut seen = Seen::default();
    let rules = start.rules();
    for seed in 0..seeds {
        let mut rng = Rng(seed * 7919 + 1);
        let mut pos = start.clone();
        let first = (pos.fen(), pos.hash());
        let mut slow = Slow::from_fen(&pos.fen(), rules.pawn_leap as i32, behind);
        for _ in 0..plies {
            let moves = pos.legal_moves();
            let slow_moves = slow.moves();
            let a: BTreeSet<_> = moves.iter().map(|&m| pos.move_name(m)).collect();
            let b: BTreeSet<_> = slow_moves.iter().map(|m| slow::name(m.0)).collect();
            assert_eq!(a, b, "{}", pos.fen());
            assert_eq!(moves.len(), a.len(), "a move is there twice: {}", pos.fen());
            assert_eq!(pos.in_check(), slow.in_check(), "{}", pos.fen());
            seen.checks += pos.in_check() as u32;
            if moves.is_empty() {
                seen.ends += 1;
                break;
            }

            // More pawn moves and rare moves, or the test would not see much of them.
            let some: Vec<_> = match rng.below(4) {
                0 | 1 => moves
                    .iter()
                    .filter(|m| m.kind != MoveKind::Normal)
                    .collect(),
                2 => moves
                    .iter()
                    .filter(|m| pos.at(m.from).unwrap().kind == Kind::Pawn)
                    .collect(),
                _ => vec![],
            };
            let mv = if some.is_empty() {
                moves[rng.below(moves.len())]
            } else {
                *some[rng.below(some.len())]
            };
            match mv.kind {
                MoveKind::Castle => seen.castles += 1,
                MoveKind::EnPassant => seen.en_passant += 1,
                MoveKind::Promotion(_) => seen.promotions += 1,
                MoveKind::Normal => {}
            }
            let name = pos.move_name(mv);
            pos.make(mv);
            slow = slow_moves
                .into_iter()
                .find(|m| slow::name(m.0) == name)
                .unwrap()
                .1;

            // The FEN has all of the state, and its hash is the same.
            let fen = pos.fen();
            let again = Position::from_fen_with(&fen, forward).unwrap();
            assert_eq!(again.fen(), fen);
            assert_eq!(again.hash(), pos.hash(), "{fen}");
            let mut from_fen = Slow::from_fen(&fen, rules.pawn_leap as i32, behind);
            // The real rules forget en passant when no capture is legal.
            if fen.split(' ').nth(3) == Some("-") {
                from_fen.passed = slow.passed.clone();
                from_fen.passer = slow.passer;
            }
            from_fen.rights.sort();
            let mut want = slow.clone();
            want.rights.sort();
            assert_eq!(from_fen, want, "{fen}");
        }
        while pos.unmake().is_some() {}
        assert_eq!((pos.fen(), pos.hash()), first);
    }
    println!("{}: {seen:?}", start.size());
    seen
}

fn start(size: &str, setup: Setup) -> Position {
    let size: BoardSize = size.parse().unwrap();
    Position::with(size, setup, Forward::Full)
}

fn check(size: &str, setup: Setup, seeds: u64) {
    let seen = games(&start(size, setup), seeds, 300);
    assert!(seen.castles > 0 && seen.en_passant > 0 && seen.promotions > 0 && seen.checks > 0);
}

// One test for each size, so that they run at the same time.
macro_rules! sizes {
    ($($name:ident: $size:literal $setup:ident $seeds:literal,)*) => {
        $(#[test]
        fn $name() {
            check($size, Setup::$setup, $seeds);
        })*
    };
}

sizes! {
    s8x8: "8x8" Centred 60,
    s8x9: "8x9" Centred 60,
    s10x10: "10x10" Centred 80,
    s10x8_normal: "10x8" Normal 40,
    s12x10_normal: "12x10" Normal 50,
    s12x12: "12x12" Centred 30,
    s26x9_normal: "26x9" Normal 12,
}

// Random games on tall boards seldom get to en passant. See `long_leaps`.
#[test]
fn s14x18_normal() {
    let seen = games(&start("14x18", Setup::Normal), 12, 300);
    assert!(seen.castles > 0 && seen.checks > 0);
}

#[test]
fn s8x18() {
    let seen = games(&start("8x18", Setup::Centred), 30, 300);
    assert!(seen.castles > 0 && seen.promotions > 0 && seen.checks > 0);
}

#[test]
fn s26x26_normal() {
    games(&start("26x26", Setup::Normal), 2, 100);
}

#[test]
fn s12x10_powerful() {
    let seen = games(&start("12x10", Setup::Powerful), 20, 300);
    assert!(seen.checks > 0);
}

#[test]
fn s14x14_queens() {
    let seen = games(&start("14x14", Setup::Queens), 10, 300);
    assert!(seen.checks > 0);
}

#[test]
fn pieces_forward() {
    let mut all = Seen::default();
    for (size, setup) in [("8x12", Setup::Centred), ("12x13", Setup::Normal)] {
        for forward in Forward::ALL {
            let pos = Position::with(size.parse().unwrap(), setup, forward);
            let seen = games_from(&pos, forward, 15, 300);
            all.castles += seen.castles;
            all.en_passant += seen.en_passant;
            all.promotions += seen.promotions;
        }
    }
    assert!(all.castles > 0 && all.en_passant > 0 && all.promotions > 0);
}

/// Pawns that wait beside the long first moves of the other side.
#[test]
fn long_leaps() {
    let fen = "4k3/p1p1p1p1/8/1P6/8/3P4/5P2/8/8/8/8/5p2/3p4/8/1p6/8/P1P1P1P1/4K3 w - - 0 1";
    let seen = games(&Position::from_fen(fen).unwrap(), 200, 60);
    assert!(seen.en_passant > 50 && seen.promotions > 0 && seen.checks > 0);
}

#[test]
fn slow_rules_know_the_8x8_counts() {
    let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
    assert_eq!(Slow::from_fen(fen, 2, 0).perft(2), 2039);
}
