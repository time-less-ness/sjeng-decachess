//! Position counts. The 8x8 numbers are the published ones. The 10x10 number
//! is from the old C program.

use chesscore::Position;

fn check(fen: &str, depth: u32, want: u64) {
    let mut pos = Position::from_fen(fen).unwrap();
    let (fen, hash) = (pos.fen(), pos.hash());
    assert_eq!(pos.perft(depth), want, "{fen}");
    assert_eq!((pos.fen(), pos.hash()), (fen, hash));
}

#[test]
fn start_8x8() {
    check(
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        5,
        4_865_609,
    );
}

#[test]
fn kiwipete() {
    check(
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        4,
        4_085_603,
    );
}

#[test]
fn en_passant_pins() {
    check("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 6, 11_030_083);
}

#[test]
fn promotions() {
    check(
        "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
        5,
        15_833_292,
    );
}

#[test]
fn castling_and_promotion() {
    check(
        "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
        4,
        2_103_487,
    );
}

#[test]
fn middle_game() {
    check(
        "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
        4,
        3_894_594,
    );
}

#[test]
fn start_10x10() {
    let start = "1rnbqkbnr1/1pppppppp1/10/10/10/10/10/10/1PPPPPPPP1/1RNBQKBNR1 w KQkq - 0 1";
    assert_eq!(Position::new("10x10".parse().unwrap()).fen(), start);
    check(start, 5, 13_074_134);
}
