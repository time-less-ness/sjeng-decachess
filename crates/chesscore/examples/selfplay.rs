//! Two versions of the engine play a match:
//! `selfplay 10x10 200 nodes=5000 slider_growth=1 / nodes=5000 slider_growth=0`
//!
//! Keys: nodes, level, depth, noise, and the fields of EvalParams.
//! Each random opening is played twice, with the colours changed.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

use chesscore::{
    BoardSize, Color, Eval, EvalParams, Level, Limits, Outcome, Position, Search, Table,
};

#[derive(Clone, Copy, Debug)]
struct Player {
    limits: Limits,
    params: EvalParams,
}

fn player(args: &[String]) -> Player {
    let mut p = Player {
        limits: Limits::default(),
        params: EvalParams::default(),
    };
    for arg in args {
        let (key, value) = arg.split_once('=').expect("key=value");
        let v: f32 = value.parse().expect("a number");
        match key {
            "level" => p.limits = Level::new(v as u8).limits(),
            "nodes" => p.limits.nodes = v as u64,
            "depth" => p.limits.depth = v as u8,
            "noise" => p.limits.noise = v as i32,
            "slider_growth" => p.params.slider_growth = v,
            "knight_growth" => p.params.knight_growth = v,
            "usual_size" => p.params.usual_size = v as i32,
            "mobility" => p.params.mobility = v as i32,
            _ => panic!("unknown key {key}"),
        }
    }
    p
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let size: BoardSize = args[0].parse().expect("a size");
    let games: u32 = args[1].parse().expect("a number of games");
    let mid = args.iter().position(|a| a == "/").expect("a / between");
    let players = [player(&args[2..mid]), player(&args[mid + 1..])];

    let next = AtomicU32::new(0);
    let score: [AtomicU32; 3] = Default::default();
    let plies = AtomicU64::new(0);
    std::thread::scope(|s| {
        for _ in 0..12 {
            s.spawn(|| {
                let geo = Position::new(size);
                let evals = players.map(|p| Eval::new(geo.geometry(), p.params));
                let mut tables = [Table::new(16), Table::new(16)];
                loop {
                    let game = next.fetch_add(1, Relaxed);
                    if game >= games {
                        break;
                    }
                    tables.iter_mut().for_each(Table::clear);
                    let first = (game % 2) as usize;
                    let (winner, n) = play(size, game, first, &players, &evals, &mut tables);
                    plies.fetch_add(n as u64, Relaxed);
                    let slot = match winner {
                        None => 1,
                        Some(Color::White) => 2 * first,
                        Some(Color::Black) => 2 * (1 - first),
                    };
                    score[slot].fetch_add(1, Relaxed);
                }
            });
        }
    });
    let [win, draw, loss] = score.map(|s| s.into_inner() as f64);
    let n = win + draw + loss;
    let mean = (win + draw / 2.0) / n;
    let var = (win * (1.0 - mean).powi(2) + draw * (0.5 - mean).powi(2) + loss * mean.powi(2)) / n;
    let error = 2.0 * (var / n).sqrt();
    let elo = |p: f64| -400.0 * (1.0 / p.clamp(0.001, 0.999) - 1.0).log10();
    println!(
        "{size} {}: +{win} ={draw} -{loss}  {:.1}%  Elo {:+.0} ({:+.0} to {:+.0}), {} plies a game",
        args[2..].join(" "),
        mean * 100.0,
        elo(mean),
        elo(mean - error),
        elo(mean + error),
        plies.into_inner() / games as u64
    );
}

/// The winner, and the number of half moves. `white`: the player with white.
fn play(
    size: BoardSize,
    game: u32,
    white: usize,
    players: &[Player; 2],
    evals: &[Eval; 2],
    tables: &mut [Table; 2],
) -> (Option<Color>, u32) {
    let mut rng = (game / 2 + 1) as u64 * 0x9E37_79B9_7F4A_7C15;
    let mut pos = Position::new(size);
    for _ in 0..6 {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        let moves = pos.legal_moves();
        pos.make(moves[(rng % moves.len() as u64) as usize]);
    }
    loop {
        match pos.outcome() {
            Some(Outcome::Checkmate(c)) => return (Some(c), pos.ply()),
            Some(_) => return (None, pos.ply()),
            None => {}
        }
        let me = (white + pos.side() as usize) % 2;
        let limits = players[me].limits;
        let seed = game as u64 * 2 + me as u64;
        let table = &mut tables[me];
        let (mv, t) = Search::new(
            &pos,
            &evals[me],
            table,
            limits,
            seed,
            &|| false,
            &mut |_| {},
        )
        .run()
        .expect("a legal move");
        // Clearly won: do not play it to the end.
        if t.score.abs() > 1500 && limits.noise == 0 {
            let side = pos.side();
            return (
                Some(if t.score > 0 { side } else { side.other() }),
                pos.ply(),
            );
        }
        if pos.ply() > 400 {
            return (None, pos.ply());
        }
        pos.make(mv);
    }
}
