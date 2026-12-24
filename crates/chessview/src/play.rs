//! One game: the position, the players, the list of moves, undo and redo. No Godot nodes here.

use chesscore::{
    BoardSize, Color, Engine, Forward, Level, Move, Outcome, Position, Setup, Sq, Thinking,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Player {
    Human,
    Computer,
}

/// What the player chooses for a new game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub size: BoardSize,
    pub setup: Setup,
    pub forward: Forward,
    /// White, black.
    pub players: [Player; 2],
    pub level: Level,
}

impl Config {
    pub fn for_size(size: BoardSize) -> Self {
        Self {
            size,
            setup: Setup::for_size(size),
            forward: Forward::Full,
            players: [Player::Human, Player::Computer],
            level: Level::default(),
        }
    }

    /// The board is seen from the side of a human.
    pub fn seen_from(&self) -> Color {
        match self.players {
            [Player::Computer, Player::Human] => Color::Black,
            _ => Color::White,
        }
    }
}

pub struct Play {
    config: Config,
    position: Position,
    engine: Engine,
    legal: Vec<Move>,
    outcome: Option<Outcome>,
    /// The moves so far, in the usual short form.
    names: Vec<String>,
    /// Moves that were taken back. The next one is the last.
    redo: Vec<Move>,
    /// The number of moves at each change of sides.
    switches: Vec<usize>,
    /// The changes of sides that were taken back.
    undone_switches: Vec<usize>,
}

impl Play {
    pub fn new(config: Config, seed: u64) -> Self {
        let mut play = Self {
            position: Position::with(config.size, config.setup, config.forward),
            config,
            engine: Engine::new(seed),
            legal: vec![],
            outcome: None,
            names: vec![],
            redo: vec![],
            switches: vec![],
            undone_switches: vec![],
        };
        play.look();
        play.think();
        play
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn position(&self) -> &Position {
        &self.position
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn last_move(&self) -> Option<Move> {
        self.position.history().last()
    }

    pub fn is_thinking(&self) -> bool {
        self.engine.is_thinking()
    }

    /// What the computer thinks now. None: it does not think, or there is no news yet.
    pub fn thinking(&self) -> Option<Thinking> {
        self.engine.thinking().filter(|t| t.depth > 0)
    }

    /// The same in words: how deep, who is better, and the best line.
    pub fn thought(&self, t: &Thinking) -> String {
        let side = self.position.side();
        let nodes = match t.nodes {
            n if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1e6),
            n if n >= 10_000 => format!("{}k", n / 1000),
            n => n.to_string(),
        };
        let who = |good: bool| name(if good { side } else { side.other() });
        let score = match t.mate_in {
            Some(n) => format!("{} mates in {}", who(n > 0), (n.abs() + 1) / 2),
            None if t.score.abs() < 10 => "Equal".into(),
            None => format!("{} +{:.1}", who(t.score > 0), t.score.abs() as f32 / 100.0),
        };
        let mut position = self.position.clone();
        let mut line = String::new();
        for mv in t.line.iter().take(6) {
            line += &position.san(*mv);
            line.push(' ');
            position.make(*mv);
        }
        let line = line.trim_end();
        let depth = t.depth;
        format!("{score}\n{line}\nDepth {depth}, {nodes} positions")
    }

    /// The computer takes the side that is to move. For pictures.
    pub fn hand_over(&mut self, level: Level) {
        self.config.level = level;
        self.config.players[self.position.side() as usize] = Player::Computer;
        self.think();
    }

    /// The computer plays both sides.
    pub fn is_auto(&self) -> bool {
        self.config.players == [Player::Computer; 2]
    }

    /// From this position on, the computer plays both sides.
    pub fn start_auto(&mut self) {
        if self.outcome.is_some() || self.is_auto() {
            return;
        }
        self.config.players = [Player::Computer; 2];
        // The old changes of sides do not fit the new players.
        self.switches.clear();
        self.forget_redo();
        if !self.is_thinking() {
            self.think();
        }
    }

    /// If the computer plays both sides: it stops, and a human takes the side that is to move.
    pub fn stop_auto(&mut self) {
        if self.is_auto() {
            self.engine.cancel();
            self.config.players[self.position.side() as usize] = Player::Human;
        }
    }

    /// A human can move now.
    pub fn is_open(&self) -> bool {
        self.outcome.is_none() && self.player() == Player::Human
    }

    fn player(&self) -> Player {
        self.config.players[self.position.side() as usize]
    }

    /// The moves of the piece on this square. None if it is not a human's turn.
    pub fn moves_from(&self, from: Sq) -> impl Iterator<Item = Move> + '_ {
        let open = self.is_open();
        self.legal
            .iter()
            .copied()
            .filter(move |m| open && m.from == from)
    }

    /// A piece that a human can take in the hand now.
    pub fn is_mine(&self, sq: Sq) -> bool {
        let piece = self.position.at(sq);
        self.is_open() && piece.is_some_and(|p| p.color == self.position.side())
    }

    /// The move of a human. It must be one of `moves_from`.
    pub fn play(&mut self, mv: Move) {
        debug_assert!(self.is_open() && self.legal.contains(&mv));
        self.forget_redo();
        self.make(mv);
        self.think();
    }

    /// The move of the computer, when it is ready.
    pub fn poll(&mut self) -> Option<Move> {
        let mv = self.engine.poll()?.mv?;
        self.answer(mv);
        Some(mv)
    }

    fn answer(&mut self, mv: Move) {
        self.forget_redo();
        self.make(mv);
        self.think();
    }

    /// The computer must move now.
    pub fn hurry(&mut self) {
        if self.is_thinking() {
            self.engine.stop();
        }
    }

    pub fn set_level(&mut self, level: Level) {
        self.config.level = level;
        if self.is_thinking() {
            self.think();
        }
    }

    pub fn can_undo(&self) -> bool {
        self.back_to_human().is_some()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// The human can give this turn to the computer, and take the other side.
    pub fn can_switch(&self) -> bool {
        self.is_open() && self.config.players.contains(&Player::Computer)
    }

    /// Takes moves back until a human is to move. A change of sides is also taken back.
    pub fn undo(&mut self) -> bool {
        let Some(n) = self.back_to_human() else {
            return false;
        };
        self.engine.cancel();
        for _ in 0..n {
            self.names.pop();
            self.redo.extend(self.position.unmake());
        }
        if self.switches.last() == Some(&self.names.len()) {
            self.switches.pop();
            self.config.players.swap(0, 1);
            if n > 0 {
                self.undone_switches.push(self.names.len());
            }
        }
        self.look();
        true
    }

    /// One step forward. Makes the moves again that were taken back, until a human is to move.
    /// On the last move: the computer plays this turn, and the human takes the other side.
    pub fn forward(&mut self) -> bool {
        if self.redo.is_empty() {
            if !self.can_switch() {
                return false;
            }
            self.switch();
            self.think();
            return true;
        }
        self.engine.cancel();
        if self.undone_switches.last() == Some(&self.names.len()) {
            self.undone_switches.pop();
            self.switch();
        }
        while let Some(mv) = self.redo.pop() {
            self.make(mv);
            if self.player() == Player::Human {
                break;
            }
        }
        self.think();
        true
    }

    fn switch(&mut self) {
        self.config.players.swap(0, 1);
        self.switches.push(self.names.len());
    }

    fn forget_redo(&mut self) {
        self.redo.clear();
        self.undone_switches.clear();
    }

    /// How many moves to take back. Not more than to the last change of sides.
    fn back_to_human(&self) -> Option<usize> {
        let side = self.position.side();
        let turn = (1..=self.names.len().min(2)).find(|n| {
            let then = if n % 2 == 1 { side.other() } else { side };
            self.config.players[then as usize] == Player::Human
        });
        let switch = self.switches.last().map(|at| self.names.len() - at);
        turn.into_iter().chain(switch).min()
    }

    fn make(&mut self, mv: Move) {
        self.names.push(self.position.san(mv));
        self.position.make(mv);
        self.look();
    }

    fn look(&mut self) {
        self.legal = self.position.legal_moves();
        self.outcome = self.position.outcome();
    }

    fn think(&mut self) {
        if self.outcome.is_none() && self.player() == Player::Computer {
            self.engine.go(&self.position, self.config.level.limits());
        }
    }

    pub fn in_check(&self) -> Option<Sq> {
        let p = &self.position;
        p.in_check().then(|| p.king(p.side()))
    }

    /// One line for the player.
    pub fn status(&self) -> String {
        match self.outcome {
            Some(Outcome::Checkmate(winner)) => format!("Checkmate. {} wins.", name(winner)),
            Some(Outcome::Stalemate) => "Draw: no legal move.".into(),
            Some(Outcome::Repetition) => "Draw: same position three times.".into(),
            Some(Outcome::Material) => "Draw: too few pieces for a mate.".into(),
            Some(Outcome::DrawMoves) => {
                let n = self.position.rules().draw_moves;
                format!("Draw: {n} moves with no capture and no pawn move.")
            }
            None => {
                let side = name(self.position.side());
                let check = if self.position.in_check() {
                    "Check. "
                } else {
                    ""
                };
                if self.is_thinking() {
                    format!("{check}{side} thinks…")
                } else {
                    format!("{check}{side} to move.")
                }
            }
        }
    }
}

fn name(c: Color) -> &'static str {
    match c {
        Color::White => "White",
        Color::Black => "Black",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(white: Player, black: Player) -> Play {
        let config = Config {
            players: [white, black],
            level: Level::new(1),
            ..Config::for_size("10x10".parse().unwrap())
        };
        Play::new(config, 7)
    }

    fn play(p: &mut Play, name: &str) {
        let mv = p.position.parse_move(name).unwrap();
        p.play(mv);
    }

    fn wait(p: &mut Play) {
        let mv = p.engine.wait().unwrap().mv.unwrap();
        p.answer(mv);
    }

    use Player::*;

    #[test]
    fn two_humans() {
        let mut p = game(Human, Human);
        assert!(!p.can_undo() && !p.can_redo());
        play(&mut p, "e2e4");
        play(&mut p, "f9f7");
        assert_eq!(p.names(), ["e4", "f7"]);
        // One move at a time.
        assert!(p.undo());
        assert_eq!(p.names(), ["e4"]);
        assert_eq!(p.position.side(), Color::Black);
        assert!(p.forward());
        assert_eq!(p.names(), ["e4", "f7"]);
        // Another move ends the old line.
        assert!(p.undo());
        play(&mut p, "e9e8");
        assert!(!p.can_redo());
    }

    #[test]
    fn undo_goes_back_to_the_human() {
        let mut p = game(Human, Computer);
        play(&mut p, "e2e4");
        assert!(p.is_thinking() && !p.is_open());
        assert_eq!(p.moves_from(0).count(), 0);
        // While the computer thinks: only the own move.
        assert!(p.undo());
        assert!(p.names().is_empty() && p.is_open() && !p.is_thinking());
        play(&mut p, "e2e4");
        wait(&mut p);
        assert_eq!(p.names().len(), 2);
        let reply = p.names()[1].clone();
        assert!(p.undo());
        assert!(p.names().is_empty() && p.is_open());
        assert!(p.forward());
        assert_eq!(p.names(), ["e4".to_string(), reply]);
        assert!(p.is_open());
    }

    #[test]
    fn redo_of_a_lone_move_makes_the_computer_think() {
        let mut p = game(Human, Computer);
        play(&mut p, "e2e4");
        p.undo();
        p.forward();
        assert!(p.is_thinking());
    }

    #[test]
    fn forward_on_the_last_move_changes_sides() {
        let mut p = game(Human, Computer);
        assert!(p.can_switch() && p.forward());
        assert_eq!(p.config().players, [Computer, Human]);
        // Not two times: it is the turn of the computer.
        assert!(p.is_thinking() && !p.can_switch() && !p.forward());
        // Back before the computer has moved.
        assert!(p.undo() && p.is_open() && !p.is_thinking());
        assert_eq!(p.config().players, [Human, Computer]);
        assert!(!p.can_undo() && !p.can_redo());

        p.forward();
        wait(&mut p);
        assert!(p.is_open() && p.position.side() == Color::Black);
        let first = p.names().to_vec();
        // Back and forward over the change of sides.
        assert!(p.undo() && p.names().is_empty() && p.is_open());
        assert_eq!(p.config().players, [Human, Computer]);
        assert!(p.forward() && p.is_open());
        assert_eq!(p.config().players, [Computer, Human]);
        assert_eq!(p.names(), first);

        // Again, now as black.
        p.forward();
        wait(&mut p);
        assert_eq!(p.config().players, [Human, Computer]);
        assert!(p.is_open() && p.names().len() == 2);
        // One change of sides at a time.
        assert!(p.undo() && p.names().len() == 1 && p.is_open());
        assert!(p.undo() && p.names().is_empty() && p.is_open());
        assert_eq!(p.config().players, [Human, Computer]);
        assert!(!p.can_undo());
    }

    #[test]
    fn two_humans_do_not_change_sides() {
        let mut p = game(Human, Human);
        assert!(!p.can_switch() && !p.forward());
    }

    #[test]
    fn tells_what_it_thinks() {
        let mut p = game(Human, Computer);
        assert!(p.thinking().is_none());
        play(&mut p, "e2e4");
        // The news stay until the move is made, also when the search has ended.
        while p.thinking().is_none() {
            std::thread::yield_now();
        }
        let mut t = p.thinking().unwrap();
        assert!(!t.candidates.is_empty());
        t.line = vec![p.position.clone().parse_move("e9e7").unwrap()];
        (t.score, t.depth, t.nodes, t.mate_in) = (150, 5, 43_210, None);
        assert_eq!(p.thought(&t), "Black +1.5\ne7\nDepth 5, 43k positions");
        t.score = -150;
        assert!(p.thought(&t).starts_with("White +1.5"));
        t.mate_in = Some(-4);
        assert!(p.thought(&t).starts_with("White mates in 2"));
        t.mate_in = Some(3);
        assert!(p.thought(&t).starts_with("Black mates in 2"));
        wait(&mut p);
        assert!(p.thinking().is_none());
    }

    #[test]
    fn computer_opens_as_white() {
        let mut p = game(Computer, Human);
        assert_eq!(p.config().seen_from(), Color::Black);
        assert!(p.is_thinking());
        wait(&mut p);
        // The human has no move to take back.
        assert!(p.is_open() && !p.can_undo() && !p.undo());
    }

    #[test]
    fn computers_play_to_the_end() {
        let mut p = game(Computer, Computer);
        for _ in 0..1000 {
            if p.outcome.is_some() {
                break;
            }
            assert!(!p.can_undo());
            wait(&mut p);
        }
        assert!(!p.is_thinking());
        assert!(
            p.status().contains("wins") || p.status().contains("Draw") || p.names().len() == 1000
        );
    }

    #[test]
    fn a_human_stops_two_computers() {
        for moves in [2, 3] {
            let mut p = game(Computer, Computer);
            for _ in 0..moves {
                wait(&mut p);
            }
            assert!(p.is_thinking());
            p.stop_auto();
            assert!(p.is_open() && !p.is_thinking());
            let human = p.position.side();
            assert_eq!(p.config().players[human as usize], Human);
            assert_eq!(p.config().players[human.other() as usize], Computer);
            // The human goes on, and can take moves back.
            assert!(p.undo() && p.is_open() && p.names().len() == moves - 2);
            assert!(p.forward() && p.is_open() && p.names().len() == moves);
            p.play(p.legal[0]);
            assert!(p.is_thinking());
        }
    }

    #[test]
    fn two_computers_start_in_a_game() {
        let mut p = game(Human, Computer);
        // With one computer, there is nothing to stop.
        p.stop_auto();
        assert_eq!(p.config().players, [Human, Computer]);
        // Also after a change of sides.
        p.forward();
        wait(&mut p);
        p.start_auto();
        assert!(p.is_auto() && p.is_thinking() && !p.can_undo() && !p.can_switch());
        wait(&mut p);
        wait(&mut p);
        p.stop_auto();
        assert_eq!(p.config().players, [Computer, Human]);
        assert!(p.undo() && p.is_open() && p.names().len() == 1);
        assert!(!p.can_undo());
    }

    #[test]
    fn mate_ends_the_game_and_can_be_taken_back() {
        let mut p = game(Human, Human);
        // The scholar's mate on ten ranks.
        for mv in "f2f4 b9b8 g1c5 b8b7 e1g3 i9i8 g3g9".split(' ') {
            play(&mut p, mv);
        }
        assert_eq!(p.names().last().unwrap(), "Qxg9#");
        assert_eq!(p.status(), "Checkmate. White wins.");
        assert!(!p.is_open() && p.in_check().is_some());
        // The computer cannot go on.
        p.start_auto();
        assert!(!p.is_auto() && !p.is_thinking());
        assert!(p.undo() && p.is_open());
        assert_eq!(p.status(), "White to move.");
    }
}
