use chesscore::{BoardSize, Color, Outcome, Position, Rules, Setup};

fn play(pos: &mut Position, moves: &str) {
    for m in moves.split_whitespace() {
        let mv = pos.parse_move(m);
        pos.make(mv.unwrap_or_else(|| panic!("{m} is not legal: {}", pos.fen())));
    }
}

fn start(size: &str) -> Position {
    Position::new(size.parse().unwrap())
}

fn fen(fen: &str) -> Position {
    Position::from_fen(fen).unwrap()
}

#[test]
fn setups() {
    let row = |size: &str, setup| {
        let size: BoardSize = size.parse().unwrap();
        let pos = Position::with(size, setup, Rules::for_size(size));
        pos.fen().split('/').take(2).collect::<Vec<_>>().join("/")
    };
    // As in the old program.
    assert_eq!(row("10x10", Setup::Centred), "1rnbqkbnr1/1pppppppp1");
    assert_eq!(row("8x8", Setup::Queens), "rnbqkbnr/pppppppp");
    assert_eq!(row("10x10", Setup::Normal), "brnbqkbnrb/pppppppppp");
    assert_eq!(row("12x10", Setup::Normal), "rbrnbqkbnrbr/pppppppppppp");
    assert_eq!(row("14x18", Setup::Normal), "brbrnbqkbnrbrb/pppppppppppppp");
    assert_eq!(row("12x10", Setup::Powerful), "rqrnbqkbnrqr/pppppppppppp");
    assert_eq!(row("12x10", Setup::Queens), "qqrnbqkbnrqq/pppppppppppp");
    assert_eq!(row("14x18", Setup::Centred), "3rnbqkbnr3/3pppppppp3");
    assert!(start("12x10").fen().contains("/pppppppppppp/12/"));
}

/// With other pieces before the back rank, White had a mate in one move on wide, low boards.
#[test]
fn no_captures_or_checks_at_the_start() {
    for files in (8..=26).step_by(2) {
        for ranks in 8..=26 {
            let size = BoardSize::new(files, ranks).unwrap();
            for setup in Setup::ALL {
                let mut pos = Position::with(size, setup, Rules::for_size(size));
                assert!(!pos.in_check());
                for mv in pos.legal_moves() {
                    assert_eq!(pos.at(mv.to), None, "{size} {setup:?}");
                    pos.make(mv);
                    assert!(!pos.in_check(), "{size} {setup:?}");
                    pos.unmake();
                }
            }
        }
    }
}

#[test]
fn pawn_leap_by_size() {
    let leap = |s: &str| Rules::for_size(s.parse().unwrap()).pawn_leap;
    assert_eq!(["8x8", "10x10", "10x12", "14x18"].map(leap), [2, 2, 3, 6]);
}

#[test]
fn long_leap_can_be_taken_on_each_passed_square() {
    // 18 ranks: d2 goes to d8 and passes d3 to d7.
    for (black, take) in [("4", "d3"), ("8", "d7")] {
        let mut pos = start("8x18");
        // Bring a black pawn to e4 or e8.
        play(&mut pos, "a2a3 e17e11 a3a4 e11e10 a4a5 e10e9 a5a6 e9e8");
        let mut white = ["b2b3", "b3b4", "b4b5", "b5b6"].iter();
        for r in (black.parse::<u8>().unwrap()..8).rev() {
            play(&mut pos, white.next().unwrap());
            play(&mut pos, &format!("e{}e{r}", r + 1));
        }
        play(&mut pos, "d2d8");
        assert!(pos.fen().contains(" b KQkq d3 "), "{}", pos.fen());
        let ep = pos.parse_move(&format!("e{black}{take}")).unwrap();
        assert_eq!(pos.san(ep), format!("ex{take}"));
        pos.make(ep);
        assert_eq!(pos.at(pos.parse_sq("d8").unwrap()), None);
    }
}

#[test]
fn castling_10x10() {
    let mut pos = fen("1r3k2r1/10/10/10/10/10/10/10/10/1R3K2R1 w KQkq - 0 1");
    let short = pos.parse_move("f1h1").unwrap();
    assert_eq!(pos.san(short), "O-O");
    pos.make(short);
    assert!(pos
        .fen()
        .starts_with("1r3k2r1/10/10/10/10/10/10/10/10/1R4RK2 b kq"));
    pos.unmake();
    let long = pos.parse_move("f1d1").unwrap();
    assert_eq!(pos.san(long), "O-O-O");
    pos.make(long);
    assert!(pos
        .fen()
        .starts_with("1r3k2r1/10/10/10/10/10/10/10/10/3KR3R1 b kq"));
}

#[test]
fn ends_of_the_game() {
    let mut pos = start("8x8");
    play(&mut pos, "f2f3 e7e5 g2g4");
    assert_eq!(pos.outcome(), None);
    let mate = pos.parse_move("d8h4").unwrap();
    assert_eq!(pos.san(mate), "Qh4#");
    pos.make(mate);
    assert_eq!(pos.outcome(), Some(Outcome::Checkmate(Color::Black)));

    assert_eq!(
        fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").outcome(),
        Some(Outcome::Stalemate)
    );

    let mut pos = start("10x10");
    play(&mut pos, "c1d3 c10d8 d3c1 d8c10 c1d3 c10d8 d3c1");
    assert_eq!(pos.outcome(), None);
    play(&mut pos, "d8c10");
    assert_eq!(pos.outcome(), Some(Outcome::Repetition));
}

#[test]
fn draw_by_move_count_grows_with_the_board() {
    assert_eq!(fen("r6k/8/8/8/8/8/8/K7 w - - 99 80").outcome(), None);
    let draw = Some(Outcome::DrawMoves);
    assert_eq!(fen("r6k/8/8/8/8/8/8/K7 w - - 100 80").outcome(), draw);
    let tall = |n| format!("r6k/{}K7 w - - {n} 80", "8/".repeat(16));
    assert_eq!(fen(&tall(179)).outcome(), None);
    assert_eq!(fen(&tall(180)).outcome(), draw);
}

#[test]
fn not_enough_material() {
    let out = |s: &str| fen(&format!("7k/8/8/8/8/8/8/{s} w - - 0 1")).outcome();
    let draw = Some(Outcome::Material);
    assert_eq!(out("K7"), draw);
    assert_eq!(out("K4N2"), draw);
    assert_eq!(out("K1B1B3"), draw);
    assert_eq!(out("K1BB4"), None);
    assert_eq!(out("K3NN2"), None);
    assert_eq!(out("K4R2"), None);
}

#[test]
fn short_move_names() {
    let mut pos = fen("4k3/8/8/8/8/8/8/R3K2R w - - 0 1");
    let mv = pos.parse_move("a1d1").unwrap();
    assert_eq!(pos.san(mv), "Rd1");
    let mut pos = fen("5k2/8/8/8/Q6Q/8/8/K6Q w - - 0 1");
    let mv = pos.parse_move("h4e4").unwrap();
    assert_eq!(pos.san(mv), "Qh4e4");
    let mut pos = fen("10/P9/8k1/10/10/10/10/10/10/K9 w - - 0 1");
    let mv = pos.parse_move("a9a10q").unwrap();
    assert_eq!(pos.san(mv), "a10=Q");
}

#[test]
fn bad_fens() {
    for s in [
        "",
        "8/8/8 w - - 0 1",
        "k7/8/8/8/8/8/8/8 w - - 0 1",
        "kk6/8/8/8/8/8/8/K7 w - - 0 1",
        "k7/8/8/8/8/8/8/K6P w - - 0 1",
        "k7/9/8/8/8/8/8/K7 w - - 0 1",
        "k7/8/8/8/8/8/8/K6x w - - 0 1",
        "k7/8/8/8/8/8/8/K7 w K - 0 1",
        "k7/8/8/8/8/8/8/K7 w - e6 0 1",
        "k7/8/8/8/8/8/8/K7 w - é 0 1",
        "k7/8/8/8/8/8/8/R6K w - - 0 1",
        "k7/99999999999999999999999/8/8/8/8/8/K7 w - - 0 1",
    ] {
        assert!(Position::from_fen(s).is_err(), "{s}");
    }
}
