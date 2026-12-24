//! The engine on its own thread. No call here waits, except `wait` and drop.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::{BoardSize, Color, Eval, EvalParams, Limits, Move, Position, Search, Table, Thinking};

const TABLE_MB: usize = 64;

/// How strong the engine plays: 1 to 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Level(u8);

impl Level {
    pub const MIN: Level = Level(1);
    pub const MAX: Level = Level(8);

    /// Numbers out of range go to the nearest level.
    pub fn new(n: u8) -> Self {
        Self(n.clamp(Self::MIN.0, Self::MAX.0))
    }

    pub fn number(self) -> u8 {
        self.0
    }

    /// Low levels look less far and make errors. High levels take more time.
    pub fn limits(self) -> Limits {
        let (depth, noise, ms) = match self.0 {
            1 => (1, 150, 1000),
            2 => (2, 90, 1000),
            3 => (3, 60, 1000),
            4 => (4, 35, 1500),
            5 => (6, 15, 2000),
            6 => (64, 5, 1000),
            7 => (64, 5, 3000),
            _ => (64, 5, 10_000),
        };
        Limits {
            depth,
            noise,
            time: Duration::from_millis(ms),
            ..Limits::default()
        }
    }
}

impl Default for Level {
    fn default() -> Self {
        Self(4)
    }
}

/// The end of a search.
#[derive(Clone, Debug)]
pub struct Answer {
    /// None: there is no legal move.
    pub mv: Option<Move>,
    pub thinking: Thinking,
}

enum Job {
    Search(u64, Box<Position>, Limits),
    NewGame(u64),
}

struct Shared {
    /// Searches up to this number must stop.
    stop: AtomicU64,
    /// The number of the search, and its news.
    thinking: Mutex<(u64, Thinking)>,
}

pub struct Engine {
    jobs: Option<Sender<Job>>,
    answers: Receiver<(u64, Answer)>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    last: u64,
    /// The search whose answer we want.
    current: Option<u64>,
}

impl Engine {
    /// Another seed makes other games.
    pub fn new(seed: u64) -> Self {
        let (jobs, job_queue) = channel();
        let (answer, answers) = channel();
        let shared = Arc::new(Shared {
            stop: AtomicU64::new(0),
            thinking: Mutex::default(),
        });
        let theirs = shared.clone();
        let thread = std::thread::Builder::new()
            .name("chess engine".into())
            .stack_size(16 << 20)
            .spawn(move || work(job_queue, answer, &theirs, seed))
            .expect("the engine thread starts");
        Self {
            jobs: Some(jobs),
            answers,
            shared,
            thread: Some(thread),
            last: 0,
            current: None,
        }
    }

    /// Forgets the last game.
    pub fn new_game(&mut self, seed: u64) {
        self.cancel();
        self.send(Job::NewGame(seed));
    }

    /// Starts to look for a move. Cancels a search that still runs.
    pub fn go(&mut self, pos: &Position, limits: Limits) {
        self.cancel();
        self.last += 1;
        self.current = Some(self.last);
        self.send(Job::Search(self.last, Box::new(pos.clone()), limits));
    }

    /// Move now: the answer comes in a moment, with the best move so far.
    pub fn stop(&mut self) {
        self.shared.stop.store(self.last, Ordering::Relaxed);
    }

    /// Stops the search. There will be no answer.
    pub fn cancel(&mut self) {
        self.stop();
        self.current = None;
    }

    pub fn is_thinking(&self) -> bool {
        self.current.is_some()
    }

    /// The answer, once, when the search is complete.
    pub fn poll(&mut self) -> Option<Answer> {
        while let Ok((id, answer)) = self.answers.try_recv() {
            if self.current == Some(id) {
                self.current = None;
                return Some(answer);
            }
        }
        None
    }

    /// Waits for the answer. None if no search runs.
    pub fn wait(&mut self) -> Option<Answer> {
        while self.current.is_some() {
            let (id, answer) = self.answers.recv().expect("the engine thread runs");
            if self.current == Some(id) {
                self.current = None;
                return Some(answer);
            }
        }
        None
    }

    /// What the search that runs now thinks. None: no news yet.
    pub fn thinking(&self) -> Option<Thinking> {
        let news = self.shared.thinking.lock().unwrap();
        (self.current == Some(news.0)).then(|| news.1.clone())
    }

    fn send(&self, job: Job) {
        let jobs = self.jobs.as_ref().expect("only drop closes it");
        jobs.send(job).expect("the engine thread runs");
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.cancel();
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn work(jobs: Receiver<Job>, answers: Sender<(u64, Answer)>, shared: &Shared, mut seed: u64) {
    let mut table = Table::new(TABLE_MB);
    // The table is good for one kind of board and one noise. The kind: the size, and where
    // the pieces start.
    let mut table_for: Option<((BoardSize, u8), i32)> = None;
    let mut eval: Option<((BoardSize, u8), Eval)> = None;
    for job in jobs {
        let (id, pos, limits) = match job {
            Job::NewGame(s) => {
                seed = s;
                table_for = None;
                continue;
            }
            Job::Search(id, pos, limits) => (id, pos, limits),
        };
        let kind = (pos.size(), pos.geometry().home_rank(Color::White));
        if table_for != Some((kind, limits.noise)) {
            table.clear();
            table_for = Some((kind, limits.noise));
        }
        if eval.as_ref().is_none_or(|e| e.0 != kind) {
            eval = Some((kind, Eval::new(pos.geometry(), EvalParams::default())));
        }
        let (_, eval) = eval.as_ref().expect("made above");
        let stop = || shared.stop.load(Ordering::Relaxed) >= id;
        let mut report = |news: &Thinking| {
            *shared.thinking.lock().unwrap() = (id, news.clone());
        };
        let found = Search::new(&pos, eval, &mut table, limits, seed, &stop, &mut report).run();
        let answer = match found {
            Some((mv, thinking)) => Answer {
                mv: Some(mv),
                thinking,
            },
            None => Answer {
                mv: None,
                thinking: Thinking::default(),
            },
        };
        if answers.send((id, answer)).is_err() {
            return;
        }
    }
}
