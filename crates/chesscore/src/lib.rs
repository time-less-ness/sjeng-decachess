//! Chess on boards of any size. No Godot here.
//!
//! `Position` has the rules: legal moves, make and unmake, and the end of the game.
//! `Engine` finds moves on its own thread.

mod engine;
mod eval;
mod geometry;
mod moves;
mod notation;
mod piece;
mod position;
mod rules;
mod search;
mod size;
mod table;

pub use engine::{Answer, Engine, Level};
pub use eval::{Eval, EvalParams};
pub use geometry::{Geometry, Sq};
pub use moves::{Move, MoveKind};
pub use notation::FenError;
pub use piece::{Color, Kind, Piece};
pub use position::{Outcome, Position};
pub use rules::{Forward, Rules, Setup};
pub use search::{Candidate, Limits, Search, Thinking};
pub use size::{BoardSize, SizeError};
pub use table::Table;
