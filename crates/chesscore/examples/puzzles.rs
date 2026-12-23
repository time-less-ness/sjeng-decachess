//! Solves puzzles from an EPD file with "bm" or "am": `puzzles FILE MILLISECONDS`.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use chesscore::{Eval, EvalParams, Limits, Position, Search, Table};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, ms] = &args[..] else {
        panic!("usage: puzzles FILE MILLISECONDS");
    };
    let limits = Limits {
        time: Duration::from_millis(ms.parse().expect("a number")),
        ..Limits::default()
    };
    let text = std::fs::read_to_string(file).expect("the file");
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let (next, good, nodes, depths) = (
        AtomicUsize::new(0),
        AtomicU32::new(0),
        AtomicU64::new(0),
        AtomicU32::new(0),
    );
    // Not all cores: the time per puzzle must be real.
    std::thread::scope(|s| {
        for _ in 0..12 {
            s.spawn(|| {
                let mut table = Table::new(32);
                while let Some(line) = lines.get(next.fetch_add(1, Relaxed)) {
                    let fen: Vec<&str> = line.split_whitespace().take(4).collect();
                    let mut pos = Position::from_fen(&fen.join(" ")).expect(line);
                    let eval = Eval::new(pos.geometry(), EvalParams::default());
                    table.clear();
                    let (mv, t) =
                        Search::new(&pos, &eval, &mut table, limits, 0, &|| false, &mut |_| {})
                            .run()
                            .expect("a legal move");
                    let san = clean(&pos.san(mv));
                    let has = |op: &str| {
                        let rest = line.split(op).nth(1)?;
                        let list = rest.split(';').next()?;
                        Some(list.split_whitespace().any(|m| clean(m) == san))
                    };
                    let ok = has(" bm ").unwrap_or(true) && !has(" am ").unwrap_or(false);
                    good.fetch_add(ok as u32, Relaxed);
                    nodes.fetch_add(t.nodes, Relaxed);
                    depths.fetch_add(t.depth as u32, Relaxed);
                    if !ok {
                        println!("no: {san:8} depth {:2}  {line}", t.depth);
                    }
                }
            });
        }
    });
    let n = lines.len() as f64;
    println!(
        "{} of {} right, mean depth {:.1}, mean nodes {:.0}",
        good.into_inner(),
        lines.len(),
        depths.into_inner() as f64 / n,
        nodes.into_inner() as f64 / n
    );
}

fn clean(san: &str) -> String {
    san.replace(['+', '#', '!', '?', '='], "")
}
