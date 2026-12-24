use std::time::{Duration, Instant};

use chesscore::{BoardSize, Engine, Eval, EvalParams, Level, Limits, Outcome, Position};
use chesscore::{Forward, Move, Search, Setup, Table, Thinking};

fn search(pos: &Position, limits: Limits) -> (Move, Thinking) {
    let eval = Eval::new(pos.geometry(), EvalParams::default());
    let mut table = Table::new(16);
    Search::new(pos, &eval, &mut table, limits, 1, &|| false, &mut |_| {})
        .run()
        .unwrap()
}

fn depth(depth: u8) -> Limits {
    Limits {
        depth,
        ..Limits::default()
    }
}

fn best(fen: &str, d: u8) -> (String, Thinking) {
    let mut pos = Position::from_fen(fen).unwrap();
    let (mv, thinking) = search(&pos, depth(d));
    (pos.san(mv), thinking)
}

#[test]
fn finds_mates() {
    let (mv, t) = best("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", 3);
    assert_eq!((mv.as_str(), t.mate_in), ("Ra8#", Some(1)));
    // Two rooks, on a 12x10 board: mate in 1 move.
    let (_, t) = best("11k/R11/1R10/12/12/12/12/12/12/K11 w - - 0 1", 6);
    assert_eq!(t.mate_in, Some(1), "{t:?}");
    // The side that loses sees it too.
    let (_, t) = best("6k1/R7/8/8/8/8/1R6/K7 b - - 0 1", 5);
    assert_eq!(t.mate_in, Some(-2), "{t:?}");
}

#[test]
fn wins_material() {
    // A fork, then the queen.
    let (mv, t) = best("q3k3/8/8/3N4/8/8/P7/4K3 w - - 0 1", 5);
    assert_eq!(mv, "Nc7+");
    assert!(t.score > 100);
    // Do not take a pawn that has a guard.
    let (mv, _) = best("4k3/2p5/3p4/8/8/8/8/3QK3 w - - 0 1", 4);
    assert_ne!(mv, "Qxd6");
}

#[test]
fn stalemate_is_a_draw() {
    // The only way out for white: give the rook. Kxg7 is stalemate.
    let (mv, t) = best("7k/7p/8/8/8/8/2q5/K5R1 w - - 0 1", 5);
    assert_eq!(mv, "Rg8+", "{t:?}");
    assert_eq!(t.score, 0);
    let mut pos = Position::from_fen("7k/5Q2/8/6K1/8/8/8/8 w - - 0 1").unwrap();
    let (mv, t) = search(&pos, depth(6));
    pos.make(mv);
    assert_ne!(pos.outcome(), Some(Outcome::Stalemate));
    assert!(t.mate_in.is_some_and(|n| n > 0), "{t:?}");
}

#[test]
fn lines_are_legal_on_all_sizes() {
    for size in ["8x8", "10x10", "12x10", "14x18", "26x26", "8x26", "26x8"] {
        let size: BoardSize = size.parse().unwrap();
        for setup in Setup::ALL {
            let mut pos = Position::with(size, setup, Forward::Full);
            let before = pos.fen();
            let limits = Limits {
                nodes: 30_000,
                ..Limits::default()
            };
            let (mv, t) = search(&pos, limits);
            assert_eq!(t.line[0], mv);
            assert!(t.depth >= 2, "{size} {setup:?}");
            for &mv in &t.line {
                assert!(pos.legal_moves().contains(&mv), "{size}");
                pos.make(mv);
            }
            while pos.unmake().is_some() {}
            assert_eq!(pos.fen(), before);
            let shares: f32 = t.candidates.iter().map(|c| c.share).sum();
            assert!((shares - 1.0).abs() < 0.01, "{size}: {shares}");
        }
    }
}

#[test]
fn same_seed_same_moves() {
    let pos = Position::new("10x10".parse().unwrap());
    let limits = Limits {
        noise: 50,
        ..depth(4)
    };
    assert_eq!(search(&pos, limits).0, search(&pos, limits).0);
}

#[test]
fn thread_answers_and_reports() {
    let mut engine = Engine::new(1);
    let pos = Position::new("12x10".parse().unwrap());
    assert!(engine.wait().is_none());
    engine.go(&pos, Limits::default());
    let start = Instant::now();
    while engine.thinking().is_none_or(|t| t.depth < 3) {
        assert!(engine.poll().is_none());
        assert!(start.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    }
    let news = engine.thinking().unwrap();
    assert!(news.candidates.len() > 1 && news.nodes > 0);

    // "Move now" gives an answer at once.
    let stop = Instant::now();
    engine.stop();
    let answer = engine.wait().unwrap();
    assert!(stop.elapsed() < Duration::from_millis(500));
    assert!(pos.clone().legal_moves().contains(&answer.mv.unwrap()));
    assert!(!engine.is_thinking() && engine.poll().is_none());
}

#[test]
fn cancelled_searches_give_no_answer() {
    let mut engine = Engine::new(1);
    let pos = Position::new(BoardSize::default());
    engine.go(&pos, Limits::default());
    engine.cancel();
    assert!(engine.wait().is_none());
    // The second search replaces the first, also on another size.
    engine.go(&pos, Limits::default());
    let small = Position::new("8x8".parse().unwrap());
    engine.go(&small, depth(3));
    let mv = engine.wait().unwrap().mv.unwrap();
    assert!(small.clone().legal_moves().contains(&mv));
    assert!(engine.poll().is_none());
    // Drop while it thinks must not hang.
    engine.new_game(2);
    engine.go(&pos, Limits::default());
}

#[test]
fn no_legal_move() {
    let mut engine = Engine::new(1);
    let pos = Position::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").unwrap();
    engine.go(&pos, Limits::default());
    assert_eq!(engine.wait().unwrap().mv, None);
}

#[test]
fn levels_stay_in_range() {
    assert_eq!(Level::new(0), Level::MIN);
    assert_eq!(Level::new(99), Level::MAX);
    for n in 1..8 {
        let (a, b) = (Level::new(n).limits(), Level::new(n + 1).limits());
        assert!(a.noise >= b.noise && a.depth <= b.depth);
    }
}

/// Games with the pieces at different places.
#[test]
fn plays_with_pieces_forward() {
    let size: BoardSize = "14x18".parse().unwrap();
    for forward in Forward::ALL {
        let mut pos = Position::with(size, Setup::Normal, forward);
        for _ in 0..6 {
            let limits = Limits {
                nodes: 20_000,
                ..Limits::default()
            };
            let (mv, _) = search(&pos, limits);
            assert!(pos.legal_moves().contains(&mv), "{forward:?}");
            print!("{} ", pos.san(mv));
            pos.make(mv);
        }
        println!("{forward:?}");
    }
}

#[test]
fn stops_on_time() {
    for size in ["12x10", "26x26"] {
        let size: BoardSize = size.parse().unwrap();
        for setup in Setup::ALL {
            let pos = Position::with(size, setup, Forward::Full);
            let limits = Limits {
                time: Duration::from_millis(200),
                ..Limits::default()
            };
            let start = Instant::now();
            search(&pos, limits);
            let time = start.elapsed();
            assert!(
                time < Duration::from_millis(700),
                "{size} {setup:?}: {time:?}"
            );
        }
    }
}
