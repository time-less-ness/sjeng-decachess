# SIZE: files x ranks, 8 to 26 each, even files.
SIZE ?= 10x10
GODOT ?= $(or $(shell command -v godot 2>/dev/null),/Applications/Godot.app/Contents/MacOS/Godot)

EXT_LIST := godot/.godot/extension_list.cfg

.PHONY: build run edit test perft puzzles match shot compare smoke check

build:
	cargo build --release

# First run: Godot must import the project once, or it does not load the Rust extension.
# Godot can crash at exit after the import, so check the file, not the exit code.
$(EXT_LIST): | build
	$(GODOT) --headless --path godot --import >/dev/null 2>&1 || true
	@[ -f $@ ] || { echo "Godot import failed: no $@"; exit 1; }

run: build $(EXT_LIST)
	$(GODOT) --path godot -- --size=$(SIZE)

edit: build $(EXT_LIST)
	$(GODOT) --path godot --editor

test:
	cargo test --release

# Count the positions after 1 to DEPTH half moves.
DEPTH ?= 4
perft:
	cargo run --release -q -p chesscore --example perft -- $(SIZE) $(DEPTH)

# Solve 300 tactical puzzles (8x8), MS milliseconds each.
MS ?= 500
puzzles:
	cargo run --release -q -p chesscore --example puzzles -- crates/chesscore/puzzles/wac.epd $(MS)

# Two versions of the engine play GAMES games. Keys: see examples/selfplay.rs.
#   make match SIZE=14x14 A="level=4" B="level=3"
GAMES ?= 100
A ?= level=4
B ?= level=3
match:
	cargo run --release -q -p chesscore --example selfplay -- $(SIZE) $(GAMES) $(A) / $(B)

# A picture of the board to SHOT. ARGS: --top, --turn=X,Y (mouse move in pixels), --zoom=2,
# --moves=e2e4,e9e7, --choose=d1, --ask=new, --bare. All are in args.rs.
SHOT ?= out/shot.png
shot: build $(EXT_LIST)
	@mkdir -p $(dir $(SHOT))
	$(GODOT) --path godot --position 20000,20000 -- --size=$(SIZE) --shot=$(abspath $(SHOT)) $(ARGS)

# The old program's start picture and ours, side by side. Needs ImageMagick.
compare: build $(EXT_LIST)
	@mkdir -p out
	$(GODOT) --path godot --position 20000,20000 --resolution 1406x1256 -- --old --shot=$(abspath out/new.png)
	magick dev/old-start.png \( out/new.png -crop 1225x1021+181+235 +repage \) +append out/compare.png
	@echo out/compare.png

# A robot mouse plays a little in the game, with no window.
smoke: build $(EXT_LIST)
	@$(GODOT) --headless --path godot -- --size=10x10 --self-test 2>&1 | tee target/smoke.log
	@grep -q 'self-test: ok' target/smoke.log && ! grep -q 'ERROR\|panic' target/smoke.log

check: test smoke
