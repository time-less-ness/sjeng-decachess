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
- Piece sets from 3D files. You can change the set during a game.
- A piece that captures looks different for 5 seconds, then slowly goes back to normal.
- Captured pieces lie beside the board, at the right hand of the player who took them.
- A 3D view that you can turn, move, and zoom.
- Thinking display: ribbons of light show the moves that the computer looks at. It is
  off by default. Press T to turn it on.

## Thinking display

The computer shows how it thinks the game will go on: up to three moves of each side. Its own
moves are blue, and yours are amber. Later moves are weaker. When it drops an idea, the idea
quickly goes away.

Full: arrows of light, a clear ghost piece that goes along each arrow, and words in the panel.
In this screenshot, we also are using the Sharp pieces, in case you want a more classic Chess
piece look and feel.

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
- **Pieces Forward:** on boards with 12 or more ranks, select how near the two sides start.
  - Full Distance: on the first ranks. The default.
  - Close Quarters: 4 empty ranks between the pawns, as in normal chess.
  - Medium Quarters: 6 empty ranks between the pawns.
  - Rear Guard, for Close or Medium: also a row of knights directly behind the pieces.
  - With an odd number of ranks, there is one more empty rank between the pawns.
  - Pawns promote on the last rank of the board, behind the start place of the other side.
- **First pawn move:** up to 2 squares on boards with 8 to 11 ranks, and in Close and Medium
  Quarters. Taller boards permit more.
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
make run SETS=People   # start with this piece set
make check             # tests, and a robot mouse that plays in the game
```

`make` also makes the chess pieces, in the folder `PieceAssets`. Git ignores this folder. If you do
not use `make`, download `ChessPieces.zip` and unzip it into `PieceAssets`.

If `make` does not find Godot, give the path: `make run GODOT=/path/to/godot`.

## Controls

Click a piece, then its target. Or drag the piece. Drag from any other place to turn the view.
If you let go of a piece in its own square, it stays where you put it in that square. If you press
Esc in a drag over another square, or the move is not legal, the piece goes back.

| Key | Action |
|---|---|
| Left | Undo |
| Right | Redo. On the last move, change sides with the computer. |
| Space | The computer moves now |
| A | The computer plays both sides, from this position on. Esc stops it. |
| N | New game |
| T | Thinking display: off (default), subtle, full |
| P | Next piece set |
| C | Classic view |
| F | Flip the board: the view of the other player |
| H | Hide or show the panel |
| ? | Show all keys |
| Esc | Close a window, or let go of a piece. If the computer plays both sides: stop, and you take the side that is to move. |

The view, as in Blender:

| | Turn | Move | Zoom |
|---|---|---|---|
| Mouse | Drag | Shift + drag, or right button | Wheel, or Ctrl + drag |
| Trackpad | Two fingers | Shift + two fingers | Pinch, or Ctrl + two fingers |

On a Mac, Cmd is the same as Ctrl.

In the thinking display, a wide arrow had much search work. Arrows with no ghost are other
moves that the computer looks at now. A ring shows a piece that a move takes. Low levels do not
look far, so they show fewer moves.

## Piece sets

Each folder in `PieceAssets` that has a file `pieces.json` is a piece set. The name of the folder is
the name of the set. Select a set in the panel, or press P. The game looks for sets when it starts.
It starts with the set of the last game. For another one, type `make run SETS="My Set"`.

```
PieceAssets/
  Round/                 made by make: do not change it, copy it
    pieces.json
    normal/              pawn, knight, bishop, rook, queen, king
    capturing/
    captured/
  Sharp/                 made by make: harder shapes, with spikes
    ...
  My Set/
    ...
```

### A new set

Make a folder in `PieceAssets` and put your meshes (`.glb`) in it. Start the game: it makes the
folders, moves the meshes into them, and writes the other files. Or type
`make set DIR="PieceAssets/My Set"`. Neither changes what is in a file that is there.

- 6 meshes: one for each piece, in `normal`, or directly in the folder of the set.
- 12: also one for each side. The name has `white` or `black` in it: `White-Pawn.glb`, `BlackKing.glb`.
- 18 or 36: also one for each look, in `normal`, `capturing` and `captured`, or with one of these
  words in the name.
- Numbers in place of the names of the pieces, as in `White-01.glb`: they are king, queen, rook,
  bishop, knight, pawn. If there are only 5, the first one is the queen and also the king, 20% larger.

You can mix these. A look with no mesh uses the normal one, at the same size. For `captured`, the
tool lays it on its side. If you change a normal mesh later, delete its files in `captured`, and
the tool makes them again.

The tool expects the front of each mesh along -Y in Blender, as most people model. So the new
`pieces.json` turns all pieces by 180 degrees, also your captured meshes. If a piece looks the wrong
way or has the wrong size, change `turn` or `size` there.

### All files of a set

Each of the three folders needs a file for each piece. The game uses the first of these that it finds:
`white-pawn.glb`, `white-pawn.json`, `pawn.glb`, `pawn.json` (or `black-...`). Capital letters are
also good.

**`.glb`: a mesh** with its own shape and materials.

- One unit is one square. The floor is y = 0, and the piece stands at x = 0, z = 0.
- The front of the piece looks along -z. In Blender, with the usual glTF export, this is +Y.
- A captured piece must lie on the floor. Its top points along -z.
- For another direction, use `turn` and `turn-captured` in `pieces.json`: see below.
- If white and black have different colours, make a file for each.
- The game uses base colour, the colours of the points (vertex colours), textures, and the other usual glTF materials. It does not use
  animations or bones.
- The name `classic` for a material is reserved: the game paints it with its own black and white.
  Then the texture coordinate u is the distance to the nearest ink line (1: no line is near), and v
  is the height, from 0 to 1.

**`.json`: a placeholder** that uses another mesh. All names are optional:

```json
{ "mesh": "normal/pawn.glb", "scale": 1.1, "rotate": [0, 90, -92.4], "move": [0, 0.22, 0.41] }
```

- `mesh`: a file in the set. Default: the normal look of the same piece.
- `scale`: one number, or `[x, y, z]`.
- `rotate`: degrees around x, y, z. The game turns around z first, then x, then y.
- `move`: in squares. Scale is first, then rotate, then move.

**`pieces.json`** is the file to change by hand. It has a table for each thing that you can change,
and a new one has all pieces in each table. Start the game again to see a change.

```json
{
  "size": { "white-king": 1.2, "pawn": 0.9 },
  "turn": { "white-knight": [0, 53, 0] }
}
```

| Table | Value | Default |
|---|---|---|
| `size` | 1.2 is 20% larger. For all three looks | 1 |
| `size-capturing`, `size-captured` | Times `size`, for this look | 1 |
| `turn` | `[x, y, z]` in degrees: y turns the piece around, x and z tilt it | white `[0, 0, 0]`, black `[0, 180, 0]` |
| `turn-captured` | The same for a captured piece | `[0, 0, 0]` |
| `move` | `[x, y, z]` in squares, seen by White: right, up, nearer | `[0, 0, 0]` |
| `move-captured` | The same for a captured piece: y is up, z is to its foot | `[0, 0, 0]` |

- `pawn` is for both sides. `white-pawn` goes before it.
- One number for a turn is also good: `53` is `[0, 53, 0]`.
- All tables are optional: the file can be `{}`. The game does not read the table `help`.
- These come after the numbers in a placeholder. The size of a placeholder is multiplied by `size`.
- The game always adds a small random turn to the captured pieces, so that they do not lie in a
  perfect line.

## Code

| Path | Contents |
|---|---|
| `crates/chesscore` | Rules and engine. Does not use Godot. |
| `crates/chessview` | Godot extension: board, pieces, camera, and panel |
| `crates/piecemaker` | Finds and completes piece sets, and makes Round and Sharp from formulas |
| `godot` | Godot project and shaders |
| `dev` | Start picture of the C version, for `make compare` |

Engine tools:

```bash
make puzzles                                     # 300 tactical puzzles
make match SIZE=14x14 A="level=4" B="level=3"    # the engine against itself
```

Other tools:

```bash
make pieces               # the sets Round and Sharp, and ChessPieces.zip
make set DIR="PieceAssets/My Set"    # write the missing files of a new set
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

## Credits

- Sjeng: Gian-Carlo Pascutto, based on work by Adrien Regimbald
- Sjeng10x10, the C version for 10x10 boards: Philo Vivero
- Sjeng-Decachess (this version): Mostly Claude Code with guidance from Timeless

## Licence

GPL v2 or later. See [COPYING](COPYING).
