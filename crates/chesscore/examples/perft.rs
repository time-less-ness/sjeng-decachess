//! Counts positions: `perft 12x10 4`, or `perft "FEN" 4`.

use std::time::Instant;

use chesscore::Position;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [board, depth] = &args[..] else {
        panic!("usage: perft SIZE|FEN DEPTH");
    };
    let mut pos = match board.parse() {
        Ok(size) => Position::new(size),
        Err(_) => Position::from_fen(board).expect("a size or a FEN"),
    };
    println!("{}", pos.fen());
    for depth in 1..=depth.parse().expect("a number") {
        let t = Instant::now();
        let n = pos.perft(depth);
        let mps = n as f64 / t.elapsed().as_secs_f64() / 1e6;
        println!("{depth}: {n} ({mps:.1} M/s)");
    }
}
