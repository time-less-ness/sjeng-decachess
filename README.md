# Sjeng Decachess

Chess on a 10x10 board, or larger, against a strong computer player.

The engine is a Rust port of [Sjeng](https://sjeng.org). The 3D board runs in
[Godot](https://godotengine.org).

![A 10x10 game in progress: 3D board on the left, move list and controls on the right](Sjeng-Decachess-Gameplay-220152.jpg)

## Features

- Boards from 8x8 to 26x26. The number of files must be even. The default is 10x10.
- 8 engine levels.
- Each side can be a human or the computer.
- Undo, redo, and a move list.
- A 3D view that you can turn, move, and zoom.
- Thinking display: ribbons of light show the moves that the computer looks at. It is
  off by default. Press T to turn it on.

## Thinking display

The computer shows how it thinks the game will go on: up to three moves of each side. Its own
moves are blue, and yours are amber. Later moves are weaker. When it drops an idea, the idea
quickly goes away.

Full: arrows of light, a clear ghost piece that goes along each arrow, and words in the panel.

![Full thinking display after 10 moves: a wide blue ribbon goes from the black queen on a10 to a blue ghost queen on a1](Sjeng-Decachess-Thinking-Full.jpg)

Subtle: only the arrows, and weaker.

![Subtle thinking display in the same position: weaker blue ribbons, no ghost piece and no words](Sjeng-Decachess-Thinking-Subtle.jpg)

## Rules on big boards

The rules are those of normal chess, with these changes:

- **Setup:** the 8 usual pieces and their pawns stand in the centre. Select what fills the side
  files in the New game window. The front row is always pawns.
  - Normal pieces: bishops and rooks. The default for 12 or more files.
  - Powerful pieces: queens and rooks.
  - Queens: only queens.
  - Empty: the default for 8 and 10 files.
- **First pawn move:** up to 2 squares on boards with 8 to 11 ranks. Taller boards permit more.
- **Draw by move count:** 50 moves on boards up to 10x10. Larger boards permit more.

![A game on a 10x18 board: White is in check from the black queen](Sjeng-Decachess-Longboard-222754.jpg)

## Build and run

You need:

- Rust 1.94 or later
- Godot 4.7 or later
- `make`

```bash
make run               # 10x10
make run SIZE=12x10    # files x ranks
make check             # tests, and a robot mouse that plays in the game
```

If `make` does not find Godot, give the path: `make run GODOT=/path/to/godot`.

## Controls

Click a piece, then its target. Or drag the piece. Drag from any other place to turn the view.

| Key | Action |
|---|---|
| Left | Undo |
| Right | Redo. On the last move, change sides with the computer. |
| Space | The computer moves now |
| N | New game |
| T | Thinking display: off (default), subtle, full |
| C | Classic view |
| F | Flip the board: the view of the other player |
| H | Hide or show the panel |
| ? | Show all keys |
| Esc | Close a window, or let go of a piece |

The view, as in Blender:

| | Turn | Move | Zoom |
|---|---|---|---|
| Mouse | Drag | Shift + drag, or right button | Wheel, or Ctrl + drag |
| Trackpad | Two fingers | Shift + two fingers | Pinch, or Ctrl + two fingers |

On a Mac, Cmd is the same as Ctrl.

In the thinking display, a wide arrow had much search work. Arrows with no ghost are other
moves that the computer looks at now. A ring shows a piece that a move takes. Low levels do not
look far, so they show fewer moves.

## Code

| Path | Contents |
|---|---|
| `crates/chesscore` | Rules and engine. Does not use Godot. |
| `crates/chessview` | Godot extension: board, pieces, camera, and panel |
| `godot` | Godot project and shaders |
| `dev` | Start picture of the C version, for `make compare` |

Engine tools:

```bash
make puzzles                                     # 300 tactical puzzles
make match SIZE=14x14 A="level=4" B="level=3"    # the engine against itself
```

Other tools:

```bash
make edit                 # open the Godot editor
make shot ARGS="--top"    # a picture to out/shot.png
make compare              # the C version and this one side by side (needs ImageMagick)
```

## TODO
 - Opening book
   - Convert the book of the C version (`standard.lrn`) for the 10x10 board.
   - Make books for other sizes: `make book SIZE=12x10`. The engine plays against itself.
   - Can one playbook be adapted to many sizes with heuristics?
 - Extra rows of pawns
 - Different piece sets from 3D models

## Credits

- Sjeng: Gian-Carlo Pascutto, based on work by Adrien Regimbald
- Sjeng10x10, the C version for 10x10 boards: Philo Vivero
- Sjeng-Decachess (this version): Mostly Claude Code with guidance from Timeless

## Licence

GPL v2 or later. See [COPYING](COPYING).
