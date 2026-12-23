//! Alpha-beta search with the ideas of Sjeng: principal variation search, null
//! move, position table, killer and history moves, and captures at the end.

use std::time::{Duration, Instant};

use crate::table::{Bound, Table};
use crate::{Eval, Kind, Move, MoveKind, Position, Sq};

const MATE: i32 = 32_000;
/// Scores above this are a mate.
const MATE_NEAR: i32 = 31_000;
const INFINITE: i32 = 32_500;
const MAX_PLY: usize = 100;
/// The best line has this many half moves, if they are known.
const LINE: usize = 8;
/// After this many nodes in one search of captures, only captures on the square of the
/// last move count. If not, it does not end when there are many queens.
const CAPTURE_NODES: u64 = 100;

/// When a search stops. It always looks at one move or more.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub depth: u8,
    pub nodes: u64,
    pub time: Duration,
    /// Makes the engine weaker: each evaluation is wrong by up to this much.
    pub noise: i32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            depth: 64,
            nodes: u64::MAX,
            time: Duration::MAX,
            noise: 0,
        }
    }
}

/// A first move that the engine looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub mv: Move,
    /// For the side to move. Exact only for the best move; for others the real
    /// score can be lower.
    pub score: i32,
    /// The part of all search work that went into this move, 0 to 1.
    pub share: f32,
}

/// What the engine thinks now.
#[derive(Clone, Debug, Default)]
pub struct Thinking {
    pub depth: u8,
    pub nodes: u64,
    /// In hundredths of a pawn, for the side to move.
    pub score: i32,
    /// Half moves to the mate. Negative: the side to move loses.
    pub mate_in: Option<i32>,
    /// The best line.
    pub line: Vec<Move>,
    /// Best first, then the moves with the most work.
    pub candidates: Vec<Candidate>,
}

struct Root {
    mv: Move,
    score: i32,
    nodes: u64,
}

/// One search. The table can stay for the next one.
pub struct Search<'a> {
    pos: Position,
    eval: &'a Eval,
    table: &'a mut Table,
    limits: Limits,
    seed: u64,
    stop: &'a dyn Fn() -> bool,
    report: &'a mut dyn FnMut(&Thinking),
    start: Instant,
    nodes: u64,
    depth: u8,
    /// A first move has a score.
    scored: bool,
    stopped: bool,
    /// The value of `nodes` at which the search of captures becomes narrow.
    narrow_at: u64,
    killers: [[Option<Move>; 2]; MAX_PLY + 1],
    /// [piece * cells + to]
    history: Vec<i32>,
    /// Move lists that are free for use again.
    lists: Vec<Vec<(i32, Move)>>,
    /// The best line from each ply.
    lines: Vec<Vec<Move>>,
}

impl<'a> Search<'a> {
    /// `stop` is asked often; `report` gets news after each first move.
    pub fn new(
        pos: &Position,
        eval: &'a Eval,
        table: &'a mut Table,
        limits: Limits,
        seed: u64,
        stop: &'a dyn Fn() -> bool,
        report: &'a mut dyn FnMut(&Thinking),
    ) -> Self {
        Self {
            history: vec![0; 12 * pos.geometry().cells()],
            pos: pos.clone(),
            eval,
            table,
            limits,
            seed,
            stop,
            report,
            start: Instant::now(),
            nodes: 0,
            depth: 0,
            scored: false,
            stopped: false,
            narrow_at: 0,
            killers: [[None; 2]; MAX_PLY + 1],
            lists: vec![],
            lines: vec![vec![]; MAX_PLY + 2],
        }
    }

    /// None if there is no legal move.
    pub fn run(mut self) -> Option<(Move, Thinking)> {
        let mut roots: Vec<Root> = self
            .pos
            .legal_moves()
            .into_iter()
            .map(|mv| Root {
                mv,
                score: -INFINITE,
                nodes: 0,
            })
            .collect();
        if let Some(mv) = self.table.get(self.pos.hash()).and_then(|e| e.mv()) {
            roots.sort_by_key(|r| r.mv != mv);
        }
        let mut best = Thinking {
            line: vec![roots.first()?.mv],
            ..Thinking::default()
        };
        for depth in 1..=self.limits.depth.clamp(1, 64) {
            self.depth = depth;
            self.root(&mut roots, &mut best);
            if self.stopped {
                break;
            }
            let only_move = roots.len() == 1 && depth >= 4;
            // Deeper search cannot find a shorter mate.
            let mate = best
                .mate_in
                .is_some_and(|n| n.unsigned_abs() <= depth as u32);
            // The next depth would not come to its end.
            let late = self.start.elapsed() > self.limits.time / 2;
            if only_move || mate || late {
                break;
            }
        }
        best.nodes = self.nodes;
        Some((best.line[0], best))
    }

    /// One depth over all first moves, with a narrow window around the last score.
    fn root(&mut self, roots: &mut [Root], best: &mut Thinking) {
        let mut wide = 25;
        let (mut low, mut high) = if self.depth < 4 || best.mate_in.is_some() {
            (-INFINITE, INFINITE)
        } else {
            (best.score - wide, best.score + wide)
        };
        loop {
            let score = self.root_window(roots, low, high, best);
            if self.stopped || (score > low && score < high) {
                return;
            }
            wide *= 4;
            if score <= low {
                low = if wide > 1000 { -INFINITE } else { score - wide };
            } else {
                high = if wide > 1000 { INFINITE } else { score + wide };
            }
        }
    }

    fn root_window(&mut self, roots: &mut [Root], low: i32, high: i32, best: &mut Thinking) -> i32 {
        let depth = self.depth as i32;
        let mut alpha = low;
        let mut top = -INFINITE;
        for i in 0..roots.len() {
            let mv = roots[i].mv;
            let before = self.nodes;
            self.pos.make(mv);
            let extra = self.pos.in_check() as i32;
            let next = depth - 1 + extra;
            let mut score = if i == 0 {
                -self.node(-high, -alpha, next, 1, true)
            } else {
                -self.node(-alpha - 1, -alpha, next, 1, true)
            };
            if i > 0 && score > alpha && score < high && !self.stopped {
                score = -self.node(-high, -alpha, next, 1, true);
            }
            self.pos.unmake();
            roots[i].nodes += self.nodes - before;
            if self.stopped {
                return top;
            }
            roots[i].score = score;
            self.scored = true;
            if score > top {
                top = score;
                if score > alpha || best.depth == 0 {
                    alpha = alpha.max(score);
                    best.line = self.whole_line(mv);
                    best.score = score;
                    best.depth = self.depth;
                    best.mate_in = mate_in(score);
                    roots[..=i].rotate_right(1);
                }
            }
            self.tell(roots, best);
            if score >= high {
                break;
            }
        }
        if top > low {
            // The best move stays first. For the others: most work first.
            roots[1..].sort_by_key(|r| std::cmp::Reverse(r.nodes));
        }
        top
    }

    /// The best line after this first move. The search can cut it short: then the table
    /// knows how it goes on.
    fn whole_line(&mut self, first: Move) -> Vec<Move> {
        let mut line = vec![first];
        line.extend_from_slice(&self.lines[1]);
        for &mv in &line {
            self.pos.make(mv);
        }
        let mut made = line.len();
        while line.len() < LINE && !self.is_draw() {
            let Some(mv) = self.table.get(self.pos.hash()).and_then(|e| e.mv()) else {
                break;
            };
            // Two positions can have the same place in the table.
            if !self.pos.legal_moves().contains(&mv) {
                break;
            }
            self.pos.make(mv);
            line.push(mv);
            made += 1;
        }
        for _ in 0..made {
            self.pos.unmake();
        }
        line
    }

    fn tell(&mut self, roots: &[Root], best: &mut Thinking) {
        best.nodes = self.nodes;
        let all = roots.iter().map(|r| r.nodes).sum::<u64>().max(1) as f32;
        best.candidates = roots
            .iter()
            .filter(|r| r.score > -INFINITE)
            .map(|r| Candidate {
                mv: r.mv,
                score: r.score,
                share: r.nodes as f32 / all,
            })
            .collect();
        if let Some((_, rest)) = best.candidates.split_first_mut() {
            rest.sort_by(|a, b| b.share.total_cmp(&a.share));
        }
        (self.report)(best);
    }

    fn check_limits(&mut self) {
        self.nodes += 1;
        // There must always be a move.
        if self.scored
            && (self.nodes >= self.limits.nodes
                || self.nodes.is_multiple_of(1024)
                    && (self.start.elapsed() >= self.limits.time || (self.stop)()))
        {
            self.stopped = true;
        }
    }

    fn evaluate(&self) -> i32 {
        let score = self.eval.score(&self.pos);
        if self.limits.noise == 0 {
            return score;
        }
        // Always the same error for the same position.
        let mut z = self.pos.hash() ^ self.seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let span = 2 * self.limits.noise as u64 + 1;
        score + ((z >> 33) % span) as i32 - self.limits.noise
    }

    fn is_draw(&self) -> bool {
        self.pos.quiet >= 2 * self.pos.rules.draw_moves
            || self.pos.repeats() > 0
            || (self.pos.pieces(crate::Color::White).len()
                + self.pos.pieces(crate::Color::Black).len()
                <= 4
                && self.pos.no_mate_material())
    }

    /// The score for the side to move. `null`: a null move is permitted here.
    fn node(&mut self, mut alpha: i32, beta: i32, depth: i32, ply: usize, null: bool) -> i32 {
        self.lines[ply].clear();
        let check = self.pos.in_check();
        if self.is_draw() {
            // Mate comes before the draw by move count.
            if check && self.pos.legal_moves().is_empty() {
                return ply as i32 - MATE;
            }
            return 0;
        }
        if depth <= 0 {
            self.narrow_at = self.nodes + CAPTURE_NODES;
            return self.captures(alpha, beta, ply, None);
        }
        self.check_limits();
        if self.stopped {
            return 0;
        }
        if ply >= MAX_PLY {
            return self.evaluate();
        }

        let wide = beta - alpha > 1;
        let hash = self.pos.hash();
        let entry = self.table.get(hash);
        if let Some(e) = entry {
            let score = from_table(e.score, ply);
            if !wide && e.depth as i32 >= depth {
                match e.bound {
                    Bound::Exact => return score,
                    Bound::Lower if score >= beta => return score,
                    Bound::Upper if score <= alpha => return score,
                    _ => {}
                }
            }
        }

        let still = if check { -INFINITE } else { self.evaluate() };
        if !wide && !check && beta.abs() < MATE_NEAR {
            // Far better than needed: a small search would not change it.
            if depth <= 3 && still - 120 * depth >= beta {
                return still;
            }
            // Good even if the other side moves twice.
            if null && depth >= 2 && still >= beta && self.has_pieces() {
                let less = 3 + depth / 5;
                self.pos.make_null();
                let score = -self.node(-beta, -beta + 1, depth - less, ply + 1, false);
                self.pos.unmake();
                if self.stopped {
                    return 0;
                }
                if score >= beta {
                    return if score > MATE_NEAR { beta } else { score };
                }
            }
        }

        let mut list = self.lists.pop().unwrap_or_default();
        self.fill(&mut list, entry.and_then(|e| e.mv()), ply, false);
        // Quiet moves cannot help a hopeless position near the end of the search.
        let hopeless = !check && depth <= 2 && still + 150 * depth + 50 <= alpha;
        let old_alpha = alpha;
        let mut best = -INFINITE;
        let mut best_move = None;
        let mut legal = 0;
        for i in 0..list.len() {
            let (order, mv) = pick(&mut list, i);
            let quiet = self.gain(mv) == 0;
            if !self.pos.try_make(mv) {
                continue;
            }
            legal += 1;
            let gives_check = self.pos.in_check();
            if hopeless && quiet && !gives_check && legal > 1 {
                self.pos.unmake();
                best = best.max(still);
                continue;
            }
            let next = depth - 1 + gives_check as i32;
            let score = if legal == 1 {
                -self.node(-beta, -alpha, next, ply + 1, true)
            } else {
                // Late moves are seldom good: look less deep first.
                let mut less = 0;
                if depth >= 3 && legal > 3 && !check && !gives_check && order < KILLER {
                    less = 1 + (legal > 8) as i32 + (legal > 24 && depth > 5) as i32;
                    less = less.min(next - 1).max(0);
                }
                let mut s = -self.node(-alpha - 1, -alpha, next - less, ply + 1, true);
                if s > alpha && less > 0 {
                    s = -self.node(-alpha - 1, -alpha, next, ply + 1, true);
                }
                if s > alpha && s < beta {
                    s = -self.node(-beta, -alpha, next, ply + 1, true);
                }
                s
            };
            self.pos.unmake();
            if self.stopped {
                break;
            }
            if score > best {
                best = score;
                if score > alpha {
                    best_move = Some(mv);
                    alpha = score;
                    let (head, tail) = self.lines.split_at_mut(ply + 1);
                    head[ply].clear();
                    head[ply].push(mv);
                    head[ply].extend_from_slice(&tail[0]);
                }
                if score >= beta {
                    if quiet {
                        self.good_quiet(mv, depth, ply);
                    }
                    break;
                }
            }
        }
        self.lists.push(list);
        if self.stopped {
            return 0;
        }
        if legal == 0 {
            return if check { ply as i32 - MATE } else { 0 };
        }
        let bound = if best >= beta {
            Bound::Lower
        } else if best > old_alpha {
            Bound::Exact
        } else {
            Bound::Upper
        };
        self.table
            .put(hash, best_move, to_table(best, ply), depth, bound);
        best
    }

    /// Only captures, until the position is quiet. In check: all moves.
    /// `last`: the target of the last move in this search.
    fn captures(&mut self, mut alpha: i32, beta: i32, ply: usize, last: Option<Sq>) -> i32 {
        self.lines[ply].clear();
        self.check_limits();
        if self.stopped {
            return 0;
        }
        if ply >= MAX_PLY {
            return self.evaluate();
        }
        let check = self.nodes < self.narrow_at && self.pos.in_check();
        let mut best = ply as i32 - MATE;
        let mut still = -INFINITE;
        if !check {
            still = self.evaluate();
            best = still;
            alpha = alpha.max(best);
            if best >= beta {
                return best;
            }
        }
        let mut list = self.lists.pop().unwrap_or_default();
        self.fill(&mut list, None, ply, !check);
        for i in 0..list.len() {
            let (order, mv) = pick(&mut list, i);
            if !check {
                // Bad captures are last.
                if order <= -CAPTURE {
                    break;
                }
                if still + self.gain(mv) + 150 <= alpha {
                    continue;
                }
                if self.nodes >= self.narrow_at && last.is_some_and(|sq| sq != mv.to) {
                    continue;
                }
            }
            if !self.pos.try_make(mv) {
                continue;
            }
            let score = -self.captures(-beta, -alpha, ply + 1, Some(mv.to));
            self.pos.unmake();
            if self.stopped {
                break;
            }
            if score > best {
                best = score;
                alpha = alpha.max(score);
                if score >= beta {
                    break;
                }
            }
        }
        self.lists.push(list);
        best
    }

    fn value(&self, kind: Kind) -> i32 {
        self.eval.values[kind as usize]
    }

    /// The material that a move wins at once.
    fn gain(&self, mv: Move) -> i32 {
        let taken = match mv.kind {
            MoveKind::EnPassant => self.value(Kind::Pawn),
            _ => self.pos.at(mv.to).map_or(0, |p| self.value(p.kind)),
        };
        let promoted = mv
            .promotion()
            .map_or(0, |k| self.value(k) - self.value(Kind::Pawn));
        taken + promoted
    }

    /// Does the side to move have more than pawns?
    fn has_pieces(&self) -> bool {
        self.pos.pieces(self.pos.side()).iter().any(|&sq| {
            self.pos
                .at(sq)
                .is_some_and(|p| !matches!(p.kind, Kind::Pawn | Kind::King))
        })
    }

    /// Makes the move list, with a number for the order of each move.
    fn fill(&self, out: &mut Vec<(i32, Move)>, first: Option<Move>, ply: usize, captures: bool) {
        let mut moves = Vec::with_capacity(64);
        if captures {
            self.pos.pseudo_captures(&mut moves);
        } else {
            self.pos.pseudo_moves(&mut moves);
        }
        out.clear();
        out.extend(moves.into_iter().map(|mv| {
            let gain = self.gain(mv);
            let order = if Some(mv) == first {
                FIRST
            } else if gain > 0 {
                let own = self.pos.at(mv.from).expect("a piece").kind;
                let under = mv.promotion().is_some_and(|k| k != Kind::Queen);
                let bad = under
                    || mv.promotion().is_none()
                        && self.value(own) > gain
                        && self.pos.exchange(mv, &self.exchange_values()) < 0;
                gain * 10 - own as i32 + if bad { -2 * CAPTURE } else { CAPTURE }
            } else if self.killers[ply][0] == Some(mv) {
                KILLER + 1
            } else if self.killers[ply][1] == Some(mv) {
                KILLER
            } else {
                self.history[self.history_slot(mv)]
            };
            (order, mv)
        }));
    }

    /// The king has a high value here: it must not be in an exchange.
    fn exchange_values(&self) -> [i32; 6] {
        let mut v = self.eval.values;
        v[Kind::King as usize] = 20_000;
        v
    }

    fn history_slot(&self, mv: Move) -> usize {
        let piece = self.pos.at(mv.from).expect("a piece");
        piece.index() * self.pos.geometry().cells() + mv.to as usize
    }

    fn good_quiet(&mut self, mv: Move, depth: i32, ply: usize) {
        if self.killers[ply][0] != Some(mv) {
            self.killers[ply] = [Some(mv), self.killers[ply][0]];
        }
        let slot = self.history_slot(mv);
        self.history[slot] += depth * depth;
        if self.history[slot] >= KILLER {
            for h in &mut self.history {
                *h /= 2;
            }
        }
    }
}

// Order numbers. Good captures are above CAPTURE and bad ones below -CAPTURE.
const FIRST: i32 = 10_000_000;
const CAPTURE: i32 = 1_000_000;
const KILLER: i32 = 500_000;

/// Moves the best of the rest to place `i`.
fn pick(list: &mut [(i32, Move)], i: usize) -> (i32, Move) {
    let mut best = i;
    for j in i + 1..list.len() {
        if list[j].0 > list[best].0 {
            best = j;
        }
    }
    list.swap(i, best);
    list[i]
}

fn mate_in(score: i32) -> Option<i32> {
    (score.abs() > MATE_NEAR).then(|| (MATE - score.abs()) * score.signum())
}

/// The table has mates as seen from its position, not from the root.
fn to_table(score: i32, ply: usize) -> i32 {
    match mate_in(score) {
        Some(_) => score + ply as i32 * score.signum(),
        None => score,
    }
}

fn from_table(score: i16, ply: usize) -> i32 {
    let score = score as i32;
    match mate_in(score) {
        Some(_) => score - ply as i32 * score.signum(),
        None => score,
    }
}
