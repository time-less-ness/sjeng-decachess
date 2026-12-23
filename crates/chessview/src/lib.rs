//! The Godot extension. The main scene has one node, `ChessGame`; it makes the rest.

mod args;
mod board;
mod figures;
mod game;
mod hand;
mod mesher;
mod mirror;
mod orbit;
mod pieces;
mod play;
mod selftest;
mod shapes;
mod thoughts;
mod ui;

use godot::prelude::*;

struct ChessExtension;

#[gdextension]
unsafe impl ExtensionLibrary for ChessExtension {}
