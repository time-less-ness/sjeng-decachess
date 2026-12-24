//! The panel, the questions "new game" and "promotion". It only makes commands: the game
//! takes them with `Ui::commands`.

use std::cell::RefCell;
use std::rc::Rc;

use chesscore::{BoardSize, Color as Side, Forward, Kind, Level, Piece, Setup};
use godot::classes::control::{LayoutPreset, MouseFilter, SizeFlags};
use godot::classes::scroll_container::ScrollMode;
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::viewport::Msaa;
use godot::classes::{
    Button, Camera3D, CanvasLayer, CenterContainer, Control, DisplayServer, Environment,
    GridContainer, HBoxContainer, Label, OptionButton, Panel, PanelContainer, ScrollContainer,
    StyleBoxFlat, SubViewport, Theme, VBoxContainer,
};
use godot::global::HorizontalAlignment;
use godot::obj::NewAlloc;
use godot::prelude::*;

use crate::board::font;
use crate::pieces::{add_lights, PieceSet};
use crate::play::{Config, Play, Player};
use crate::thoughts::Show;
use piecemaker::sets::Look;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    AskNew,
    /// Opens the table of keys, or closes it.
    Help,
    New(Config),
    Undo,
    /// Redo. On the last move: the computer plays this turn, and you take the other side.
    Forward,
    Hurry,
    /// The computer plays both sides from now on.
    StartAuto,
    /// If the computer plays both sides: you take the side that is to move.
    StopAuto,
    Classic,
    /// To the view of the other player.
    Flip,
    Level(Level),
    Thinking(Show),
    /// The number of a piece set.
    Pieces(usize),
    Promote(Kind),
    /// Close the question.
    Cancel,
}

type Commands = Rc<RefCell<Vec<Command>>>;

pub struct Ui {
    layer: Gd<CanvasLayer>,
    commands: Commands,
    /// Pixels for one unit: 2 on a screen with small pixels.
    unit: f32,
    root: Gd<Control>,
    panel: Gd<PanelContainer>,
    status: Gd<Label>,
    moves: Gd<GridContainer>,
    scroll: Gd<ScrollContainer>,
    undo: Gd<Button>,
    redo: Gd<Button>,
    hurry: Gd<Button>,
    level: Gd<OptionButton>,
    thinking: Gd<OptionButton>,
    pieces: Gd<OptionButton>,
    /// The last thought of the computer, in words.
    thought: Gd<Label>,
    question: Option<Gd<Control>>,
    /// The question is the table of keys.
    is_help: bool,
    /// The move list on the screen, and frames until it goes to the end.
    shown: Vec<String>,
    follow: u8,
}

/// The width of the panel and the gap beside it.
const PANEL: f32 = 236.0;
const INK: Color = Color::from_rgb(0.08, 0.08, 0.09);
const GREY: Color = Color::from_rgb(0.45, 0.45, 0.48);

impl Ui {
    /// `sets`: the names of the piece sets.
    pub fn new(parent: &mut Gd<Node3D>, sets: &[String]) -> Self {
        let unit = DisplayServer::singleton().screen_get_scale().max(1.0);
        let commands = Commands::default();
        let mut layer = CanvasLayer::new_alloc();
        layer.set_name("Ui");
        let mut root = Control::new_alloc();
        root.set_anchors_preset(LayoutPreset::FULL_RECT);
        root.set_mouse_filter(MouseFilter::IGNORE);
        root.set_theme(&theme(unit));
        layer.add_child(&root);
        parent.add_child(&layer);

        let mut panel = PanelContainer::new_alloc();
        panel.set_anchors_and_offsets_preset(LayoutPreset::RIGHT_WIDE);
        panel.set_offset(Edge::LEFT, -PANEL * unit);
        panel.set_offset(Edge::RIGHT, -14.0 * unit);
        panel.set_offset(Edge::TOP, 14.0 * unit);
        panel.set_offset(Edge::BOTTOM, -14.0 * unit);
        root.add_child(&panel);
        let mut column = column(unit, 8.0);
        panel.add_child(&column);

        let mut status = Label::new_alloc();
        status.set_autowrap_mode(godot::classes::text_server::AutowrapMode::WORD_SMART);
        status.set_custom_minimum_size(Vector2::new(0.0, 44.0 * unit));
        column.add_child(&status);

        let mut scroll = ScrollContainer::new_alloc();
        scroll.set_v_size_flags(SizeFlags::EXPAND_FILL);
        scroll.set_horizontal_scroll_mode(ScrollMode::DISABLED);
        let mut moves = GridContainer::new_alloc();
        moves.set_columns(3);
        moves.set_h_size_flags(SizeFlags::EXPAND_FILL);
        scroll.add_child(&moves);
        column.add_child(&scroll);

        let mut thought = text("", GREY);
        thought.set_autowrap_mode(godot::classes::text_server::AutowrapMode::WORD_SMART);
        thought.set_custom_minimum_size(Vector2::new(0.0, 92.0 * unit));
        thought.set_vertical_alignment(godot::global::VerticalAlignment::BOTTOM);
        thought.add_theme_font_size_override("font_size", (14.0 * unit) as i32);
        thought.set_visible(false);
        column.add_child(&thought);

        let hurry = button("Move now", &commands, Command::Hurry);
        column.add_child(&hurry);
        let mut back = row(unit);
        let mut undo = button("Undo", &commands, Command::Undo);
        let mut redo = button("Redo", &commands, Command::Forward);
        for b in [&mut undo, &mut redo] {
            b.set_h_size_flags(SizeFlags::EXPAND_FILL);
            back.add_child(&*b);
        }
        column.add_child(&back);
        let level = level_choice();
        let send = commands.clone();
        level.signals().item_selected().connect(move |i| {
            let level = Level::new(i as u8 + 1);
            send.borrow_mut().push(Command::Level(level));
        });
        column.add_child(&level);
        let thinking = choice(Show::ALL.map(|s| format!("Thinking: {}", s.name())), 0);
        let send = commands.clone();
        thinking.signals().item_selected().connect(move |i| {
            send.borrow_mut()
                .push(Command::Thinking(Show::ALL[i as usize]));
        });
        column.add_child(&thinking);
        let mut pieces = choice(sets.iter().map(|s| format!("Pieces: {s}")), 0);
        // A long name must not make the panel wider.
        pieces.set_clip_text(true);
        let send = commands.clone();
        pieces.signals().item_selected().connect(move |i| {
            send.borrow_mut().push(Command::Pieces(i as usize));
        });
        column.add_child(&pieces);
        let mut views = row(unit);
        for (name, command) in [
            ("Classic view", Command::Classic),
            ("Flip board", Command::Flip),
        ] {
            let mut b = button(name, &commands, command);
            b.set_h_size_flags(SizeFlags::EXPAND_FILL);
            views.add_child(&b);
        }
        column.add_child(&views);
        column.add_child(&button("New game…", &commands, Command::AskNew));

        Self {
            layer,
            commands,
            unit,
            root,
            panel,
            status,
            moves,
            scroll,
            undo,
            redo,
            hurry,
            level,
            thinking,
            pieces,
            thought,
            question: None,
            is_help: false,
            shown: vec![],
            follow: 0,
        }
    }

    /// What the player asked for since the last call.
    pub fn commands(&self) -> Vec<Command> {
        self.commands.take()
    }

    /// The same as a click on a button.
    pub fn send(&self, command: Command) {
        self.commands.borrow_mut().push(command);
    }

    pub fn toggle_panel(&mut self) {
        let on = self.panel.is_visible();
        self.panel.set_visible(!on);
    }

    /// The width in pixels that the panel takes at the right side.
    pub fn covered(&self) -> f32 {
        if self.layer.is_visible() && self.panel.is_visible() {
            PANEL * self.unit
        } else {
            0.0
        }
    }

    pub fn hide(&mut self) {
        self.layer.set_visible(false);
    }

    pub fn show_pieces(&mut self, set: usize) {
        if self.pieces.get_selected() != set as i32 {
            self.pieces.select(set as i32);
        }
    }

    /// The words stay until the next thought. None: no words.
    pub fn show_thought(&mut self, show: Show, words: Option<&str>) {
        if self.thinking.get_selected() != show as i32 {
            self.thinking.select(show as i32);
        }
        self.thought.set_visible(show == Show::Full);
        let words = words.unwrap_or_default();
        if self.thought.get_text() != words {
            self.thought.set_text(words);
        }
    }

    /// Shows the state of the game. Call it in each frame.
    pub fn show(&mut self, play: &Play) {
        let status = play.status();
        if self.status.get_text() != status.as_str() {
            self.status.set_text(&status);
        }
        self.undo.set_disabled(!play.can_undo());
        // On the last move there is nothing to redo, and the same button changes sides.
        self.redo
            .set_disabled(!play.can_redo() && !play.can_switch());
        let forward = if play.can_redo() || !play.can_switch() {
            "Redo"
        } else {
            "Switch"
        };
        if self.redo.get_text() != forward {
            self.redo.set_text(forward);
        }
        self.hurry.set_disabled(!play.is_thinking());
        let level = play.config().level.number() as i32 - 1;
        if self.level.get_selected() != level {
            self.level.select(level);
        }
        if self.shown != play.names() {
            self.list(play.names());
        }
        // The list has its new height some frames later.
        if self.follow > 0 {
            self.follow -= 1;
            self.scroll.set_v_scroll(i32::MAX / 2);
        }
    }

    fn list(&mut self, names: &[String]) {
        let same = self
            .shown
            .iter()
            .zip(names)
            .take_while(|(a, b)| a == b)
            .count();
        // Each pair of moves has three cells: number, white, black.
        let cells = |n: usize| n + n.div_ceil(2);
        let children = self.moves.get_children();
        for mut old in children.iter_shared().skip(cells(same)) {
            self.moves.remove_child(&old);
            old.queue_free();
        }
        for (i, name) in names.iter().enumerate().skip(same) {
            if i % 2 == 0 {
                let mut number = Label::new_alloc();
                number.set_text(&format!("{}.", i / 2 + 1));
                number.add_theme_color_override("font_color", GREY);
                number.set_custom_minimum_size(Vector2::new(30.0 * self.unit, 0.0));
                self.moves.add_child(&number);
            }
            let mut cell = Label::new_alloc();
            cell.set_text(name);
            cell.set_h_size_flags(SizeFlags::EXPAND_FILL);
            self.moves.add_child(&cell);
        }
        self.shown = names.to_vec();
        self.follow = 3;
    }

    pub fn is_asking(&self) -> bool {
        self.question.is_some()
    }

    pub fn is_help(&self) -> bool {
        self.is_help
    }

    pub fn close(&mut self) {
        self.is_help = false;
        if let Some(mut q) = self.question.take() {
            q.queue_free();
        }
    }

    /// A panel in the middle. A click beside it closes it.
    fn ask(&mut self, title: &str) -> Gd<VBoxContainer> {
        self.close();
        let mut back = CenterContainer::new_alloc();
        back.set_anchors_preset(LayoutPreset::FULL_RECT);
        back.set_mouse_filter(MouseFilter::STOP);
        let send = self.commands.clone();
        back.signals().gui_input().connect(move |event| {
            let click = event.try_cast::<godot::classes::InputEventMouseButton>();
            if click.is_ok_and(|e| {
                e.is_pressed() && e.get_button_index() == godot::global::MouseButton::LEFT
            }) {
                send.borrow_mut().push(Command::Cancel);
            }
        });
        let mut panel = PanelContainer::new_alloc();
        let mut column = column(self.unit, 12.0);
        let mut label = Label::new_alloc();
        label.set_text(title);
        label.set_horizontal_alignment(HorizontalAlignment::CENTER);
        label.add_theme_font_size_override("font_size", (21.0 * self.unit) as i32);
        column.add_child(&label);
        panel.add_child(&column);
        back.add_child(&panel);
        self.root.add_child(&back);
        self.question = Some(back.upcast());
        column
    }

    /// The table of all keys, and of the moves of the mouse and the trackpad.
    pub fn show_help(&mut self) {
        let unit = self.unit;
        let mut column = self.ask("Keys");
        self.is_help = true;
        if let Some(panel) = column.get_parent() {
            let mut panel = panel.cast::<PanelContainer>();
            let mut glass = paper(unit, grey(0.976, 0.88), INK, 12.0, 26.0);
            glass.set_border_width_all((2.0 * unit) as i32);
            panel.add_theme_stylebox_override("panel", &glass);
        }
        column.add_theme_constant_override("separation", (14.0 * unit) as i32);

        let chord = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        let undo = format!("← | {chord} + Z");
        let redo = format!("→ | {chord} + Shift + Z");
        let left = [
            (undo.as_str(), "Undo"),
            (&redo, "Redo, or switch sides"),
            ("Space", "Computer moves now"),
            ("N", "New game"),
            ("T", "Thinking: off, subtle, full"),
            ("P", "Next piece set"),
        ];
        let right = [
            ("A", "Computer plays both sides"),
            ("C", "Classic view"),
            ("F", "Flip board"),
            ("H", "Hide or show the panel"),
            ("?", "This table"),
            ("Esc", "Close, let go, or stop A"),
        ];
        let mut keys = GridContainer::new_alloc();
        keys.set_columns(5);
        keys.add_theme_constant_override("h_separation", (18.0 * unit) as i32);
        keys.add_theme_constant_override("v_separation", (9.0 * unit) as i32);
        for (a, b) in left.into_iter().zip(right) {
            keys.add_child(&key_caps(unit, a.0));
            keys.add_child(&text(a.1, INK));
            let mut gap = Control::new_alloc();
            gap.set_custom_minimum_size(Vector2::new(14.0 * unit, 0.0));
            keys.add_child(&gap);
            keys.add_child(&key_caps(unit, b.0));
            keys.add_child(&text(b.1, INK));
        }
        column.add_child(&keys);

        column.add_child(&line(unit));
        let zoom = format!("Wheel | {chord} + drag");
        let zoom_pad = format!("Pinch | {chord} + two fingers");
        let mut view = GridContainer::new_alloc();
        view.set_columns(3);
        view.add_theme_constant_override("h_separation", (30.0 * unit) as i32);
        view.add_theme_constant_override("v_separation", (9.0 * unit) as i32);
        for name in ["Board", "Mouse", "Trackpad"] {
            view.add_child(&text(name, GREY));
        }
        for (name, mouse, pad) in [
            ("Turn", "Drag", "Two fingers"),
            ("Move", "Shift + drag | Right drag", "Shift + two fingers"),
            ("Zoom", &zoom, &zoom_pad),
        ] {
            view.add_child(&text(name, INK));
            view.add_child(&key_caps(unit, mouse));
            view.add_child(&key_caps(unit, pad));
        }
        column.add_child(&view);
    }

    pub fn ask_promotion(&mut self, set: &PieceSet, side: Side) {
        let mut column = self.ask("Promote to");
        let mut row = row(self.unit);
        for kind in Kind::PROMOTIONS {
            let mut b = button("", &self.commands, Command::Promote(kind));
            let picture = portrait(set, Piece::new(side, kind), (84.0 * self.unit) as i32);
            b.add_child(&picture);
            if let Some(texture) = picture.get_texture() {
                b.set_button_icon(&texture);
            }
            b.set_tooltip_text(&format!("{kind:?}"));
            row.add_child(&b);
        }
        column.add_child(&row);
    }

    /// The lists in the open question, for the self-test.
    pub fn lists(&self) -> Vec<Gd<OptionButton>> {
        let Some(question) = &self.question else {
            return vec![];
        };
        let found = question
            .find_children_ex("*")
            .type_("OptionButton")
            .owned(false)
            .done();
        found.iter_shared().map(|n| n.cast()).collect()
    }

    pub fn ask_new(&mut self, now: &Config) {
        let unit = self.unit;
        let mut column = self.ask("New game");
        let mut grid = GridContainer::new_alloc();
        grid.set_columns(2);
        grid.add_theme_constant_override("h_separation", (18.0 * unit) as i32);
        grid.add_theme_constant_override("v_separation", (8.0 * unit) as i32);
        column.add_child(&grid);
        let mut line = |name: &str, choice: &Gd<OptionButton>| {
            let mut label = Label::new_alloc();
            label.set_text(name);
            grid.add_child(&label);
            let mut choice = choice.clone();
            choice.set_custom_minimum_size(Vector2::new(190.0 * unit, 0.0));
            grid.add_child(&choice);
            label
        };
        let sizes = |step: usize| (BoardSize::MIN..=BoardSize::MAX).step_by(step);
        let index = |v: u8, step: u8| ((v - BoardSize::MIN) / step) as i32;
        let files = choice(sizes(2).map(|n| n.to_string()), index(now.size.files(), 2));
        let ranks = choice(sizes(1).map(|n| n.to_string()), index(now.size.ranks(), 1));
        let sides = choice(
            Setup::ALL.map(|s| setup_name(s).to_string()),
            setup_index(now.setup),
        );
        let forward = choice(
            Forward::ALL.map(|f| forward_name(f).to_string()),
            forward_index(now.forward),
        );
        let players = |p: Player| {
            let names = ["You", "Computer"].map(String::from);
            choice(names, (p == Player::Computer) as i32)
        };
        let [white, black] = now.players.map(players);
        let mut level = level_choice();
        level.select(now.level.number() as i32 - 1);
        line("Files", &files);
        line("Ranks", &ranks);
        line("Side files", &sides);
        let forward_label = line("Pieces Forward", &forward);
        line("White", &white);
        line("Black", &black);
        line("Computer", &level);
        // Only a long board has room behind the pieces.
        let mut forward_line = [forward_label.upcast::<Control>(), forward.clone().upcast()];
        let mut show_forward = move |size: BoardSize| {
            for part in &mut forward_line {
                part.set_visible(size.ranks() >= Forward::MIN_RANKS);
            }
        };
        show_forward(now.size);
        let (f, r) = (files.clone(), ranks.clone());
        ranks
            .signals()
            .item_selected()
            .connect(move |_| show_forward(chosen_size(&f, &r)));
        // The usual setup for the new width, but keep a special one.
        let (f, r, mut s) = (files.clone(), ranks.clone(), sides.clone());
        files.signals().item_selected().connect(move |_| {
            if matches!(chosen_setup(&s), Setup::Normal | Setup::Centred) {
                s.select(setup_index(Setup::for_size(chosen_size(&f, &r))));
            }
        });

        let mut row = row(unit);
        let mut cancel = button("Cancel", &self.commands, Command::Cancel);
        cancel.set_h_size_flags(SizeFlags::EXPAND_FILL);
        row.add_child(&cancel);
        let mut start = Button::new_alloc();
        start.set_text("Start");
        start.set_h_size_flags(SizeFlags::EXPAND_FILL);
        let send = self.commands.clone();
        start.signals().pressed().connect(move || {
            let player = |c: &Gd<OptionButton>| match c.get_selected() {
                0 => Player::Human,
                _ => Player::Computer,
            };
            let size = chosen_size(&files, &ranks);
            send.borrow_mut().push(Command::New(Config {
                size,
                setup: chosen_setup(&sides),
                forward: if size.ranks() >= Forward::MIN_RANKS {
                    Forward::ALL[forward.get_selected() as usize]
                } else {
                    Forward::Full
                },
                players: [player(&white), player(&black)],
                level: Level::new(level.get_selected() as u8 + 1),
            }));
        });
        row.add_child(&start);
        column.add_child(&row);
    }
}

use godot::builtin::Side as Edge;

fn column(unit: f32, gap: f32) -> Gd<VBoxContainer> {
    let mut c = VBoxContainer::new_alloc();
    c.add_theme_constant_override("separation", (gap * unit) as i32);
    c
}

fn row(unit: f32) -> Gd<HBoxContainer> {
    let mut r = HBoxContainer::new_alloc();
    r.add_theme_constant_override("separation", (8.0 * unit) as i32);
    r
}

fn text(words: &str, color: Color) -> Gd<Label> {
    let mut l = Label::new_alloc();
    l.set_text(words);
    l.add_theme_color_override("font_color", color);
    l
}

/// Keys as small caps. "A + B": together. "A | B": one or the other.
fn key_caps(unit: f32, keys: &str) -> Gd<HBoxContainer> {
    let mut all = HBoxContainer::new_alloc();
    all.add_theme_constant_override("separation", (5.0 * unit) as i32);
    for part in keys.split_inclusive(['+', '|']) {
        let name = part.trim_end_matches(['+', '|']);
        let mut cap = PanelContainer::new_alloc();
        let mut look = paper(unit, grey(1.0, 0.95), grey(0.5, 1.0), 5.0, 1.0);
        // As a real key: thicker below.
        look.set_border_width(Edge::BOTTOM, (2.0 * unit) as i32);
        look.set_content_margin(Edge::LEFT, 8.0 * unit);
        look.set_content_margin(Edge::RIGHT, 8.0 * unit);
        cap.add_theme_stylebox_override("panel", &look);
        cap.set_v_size_flags(SizeFlags::SHRINK_CENTER);
        cap.add_child(&text(name.trim(), INK));
        all.add_child(&cap);
        if part.ends_with('+') {
            all.add_child(&text("+", GREY));
        } else if part.ends_with('|') {
            all.add_child(&text("or", GREY));
        }
    }
    all
}

fn line(unit: f32) -> Gd<Panel> {
    let mut l = Panel::new_alloc();
    l.set_custom_minimum_size(Vector2::new(0.0, unit));
    let mut look = StyleBoxFlat::new_gd();
    look.set_bg_color(grey(0.7, 1.0));
    l.add_theme_stylebox_override("panel", &look);
    l
}

fn button(text: &str, commands: &Commands, command: Command) -> Gd<Button> {
    let mut b = Button::new_alloc();
    b.set_text(text);
    // The keys are for the game.
    b.set_focus_mode(godot::classes::control::FocusMode::NONE);
    let send = commands.clone();
    b.signals()
        .pressed()
        .connect(move || send.borrow_mut().push(command));
    b
}

fn choice(items: impl IntoIterator<Item = String>, selected: i32) -> Gd<OptionButton> {
    let mut c = OptionButton::new_alloc();
    c.set_focus_mode(godot::classes::control::FocusMode::NONE);
    for item in items {
        c.add_item(&item);
    }
    c.select(selected);
    c
}

fn setup_name(setup: Setup) -> &'static str {
    match setup {
        Setup::Normal => "Normal pieces",
        Setup::Powerful => "Powerful pieces",
        Setup::Queens => "Queens",
        Setup::Centred => "Empty",
    }
}

fn setup_index(setup: Setup) -> i32 {
    let at = Setup::ALL.iter().position(|&s| s == setup);
    at.expect("ALL has each setup") as i32
}

fn forward_name(forward: Forward) -> &'static str {
    match forward {
        Forward::Full => "Full Distance",
        Forward::Close => "Close Quarters",
        Forward::Medium => "Medium Quarters",
        Forward::CloseGuard => "Close Quarters Rear Guard",
        Forward::MediumGuard => "Medium Quarters Rear Guard",
    }
}

fn forward_index(forward: Forward) -> i32 {
    let at = Forward::ALL.iter().position(|&f| f == forward);
    at.expect("ALL has each distance") as i32
}

fn chosen_setup(choice: &Gd<OptionButton>) -> Setup {
    Setup::ALL[choice.get_selected() as usize]
}

fn chosen_size(files: &Gd<OptionButton>, ranks: &Gd<OptionButton>) -> BoardSize {
    let size = BoardSize::new(
        BoardSize::MIN + 2 * files.get_selected() as u8,
        BoardSize::MIN + ranks.get_selected() as u8,
    );
    size.unwrap_or_default()
}

fn level_choice() -> Gd<OptionButton> {
    let levels = Level::MIN.number()..=Level::MAX.number();
    choice(levels.map(|n| format!("Level {n}")), 0)
}

/// A picture of one piece.
fn portrait(set: &PieceSet, piece: Piece, pixels: i32) -> Gd<SubViewport> {
    let mut view = SubViewport::new_alloc();
    view.set_use_own_world_3d(true);
    view.set_transparent_background(true);
    view.set_msaa_3d(Msaa::MSAA_4X);
    view.set_size(Vector2i::new(pixels, pixels));
    view.set_update_mode(UpdateMode::ALWAYS);
    let mut node = Node3D::new_alloc();
    set.new_body(piece, Look::Normal, &mut node);
    // The knight looks to the side.
    let turn = if piece.color == Side::White {
        40.0
    } else {
        -50.0
    };
    node.rotate_y(f32::to_radians(turn));
    view.add_child(&node);
    let mut camera = Camera3D::new_alloc();
    let mut env = Environment::new_gd();
    add_lights(&mut view.clone().upcast(), &mut env);
    camera.set_environment(&env);
    let heights = Kind::PROMOTIONS.map(|kind| set.height(Piece::new(piece.color, kind)));
    let height = heights.into_iter().fold(0.0, f32::max);
    let middle = height / 2.0;
    camera.set_orthogonal(1.15 * height, 0.1, 20.0);
    camera.set_cull_mask(1);
    let back = Vector3::new(0.0, 0.55, 1.0).normalized() * 5.0;
    let at = Vector3::UP * middle;
    camera.set_transform(Transform3D::new(Basis::IDENTITY, at + back).looking_at(at));
    view.add_child(&camera);
    view
}

fn grey(v: f32, a: f32) -> Color {
    Color::from_rgba(v, v, (v * 1.01).min(1.0), a)
}

/// A box with a thin line around it.
fn paper(unit: f32, fill: Color, line: Color, radius: f32, pad: f32) -> Gd<StyleBoxFlat> {
    let mut s = StyleBoxFlat::new_gd();
    s.set_bg_color(fill);
    s.set_border_color(line);
    s.set_border_width_all(unit as i32);
    s.set_corner_radius_all((radius * unit) as i32);
    s.set_content_margin_all(pad * unit);
    s
}

/// White paper with thin ink lines, as the frame of the board.
fn theme(unit: f32) -> Gd<Theme> {
    let paper = |fill, line, radius, pad| paper(unit, fill, line, radius, pad);
    let mut t = Theme::new_gd();
    t.set_default_font(&font());
    t.set_default_font_size((16.0 * unit) as i32);
    let panel = paper(grey(0.976, 0.93), INK, 9.0, 14.0);
    t.set_stylebox("panel", "PanelContainer", &panel);
    t.set_color("font_color", "Label", INK);
    for class in ["Button", "OptionButton"] {
        let states = [
            ("normal", 0.99, 0.62),
            ("hover", 0.93, 0.2),
            ("pressed", 0.85, 0.1),
            ("hover_pressed", 0.85, 0.1),
            ("disabled", 0.97, 0.86),
        ];
        for (state, fill, line) in states {
            let s = paper(grey(fill, 1.0), grey(line, 1.0), 6.0, 6.0);
            t.set_stylebox(state, class, &s);
        }
        for name in [
            "font_color",
            "font_hover_color",
            "font_pressed_color",
            "font_hover_pressed_color",
            "font_focus_color",
        ] {
            t.set_color(name, class, INK);
        }
        t.set_color("font_disabled_color", class, grey(0.7, 1.0));
    }
    t.set_color("modulate_arrow", "OptionButton", INK);
    t.set_constant("modulate_arrow", "OptionButton", 1);
    t.set_stylebox("panel", "PopupMenu", &paper(grey(0.99, 1.0), INK, 6.0, 6.0));
    t.set_stylebox(
        "hover",
        "PopupMenu",
        &paper(grey(0.88, 1.0), grey(0.88, 1.0), 4.0, 2.0),
    );
    t.set_color("font_color", "PopupMenu", INK);
    t.set_color("font_hover_color", "PopupMenu", INK);
    t
}
