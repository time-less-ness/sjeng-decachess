use std::sync::Arc;

use crate::geometry::step;
use crate::piece::Cell;
use crate::{BoardSize, Color, Forward, Geometry, Kind, Move, MoveKind, Piece, Rules, Setup, Sq};

const NONE: Sq = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The winner.
    Checkmate(Color),
    Stalemate,
    /// The same position for the third time.
    Repetition,
    /// `Rules::draw_moves` with no capture and no pawn move.
    DrawMoves,
    /// No side has the pieces for a mate.
    Material,
}

#[derive(Clone, Debug)]
struct Undo {
    mv: Move,
    captured: Option<Piece>,
    castling: u8,
    ep_pawn: Sq,
    quiet: u16,
    hash: u64,
}

/// A board with pieces, the side to move, and the moves that led here.
#[derive(Clone, Debug)]
pub struct Position {
    pub(crate) geo: Arc<Geometry>,
    pub(crate) rules: Rules,
    cells: Vec<Cell>,
    /// The squares of each side's pieces, in no fixed order.
    pieces: [Vec<Sq>; 2],
    /// For a square with a piece: its place in `pieces`.
    slot: Vec<u8>,
    kings: [Sq; 2],
    pub(crate) side: Color,
    pub(crate) castling: u8,
    /// The pawn that can be taken en passant. NONE if there is no legal way to take it.
    pub(crate) ep_pawn: Sq,
    /// Half moves since the last capture or pawn move.
    pub(crate) quiet: u16,
    pub(crate) hash: u64,
    /// Half moves before the first one in `undo`, from a FEN.
    pub(crate) start_ply: u32,
    undo: Vec<Undo>,
}

/// The bit for one castling right.
pub(crate) fn castling_bit(color: Color, king_side: bool) -> u8 {
    1 << (color as u8 * 2 + !king_side as u8)
}

impl Position {
    /// The start position, with the usual setup and rules for this size.
    pub fn new(size: BoardSize) -> Self {
        Self::with(size, Setup::for_size(size), Forward::Full)
    }

    pub fn with(size: BoardSize, setup: Setup, forward: Forward) -> Self {
        let mut pos = Self::empty(size, forward);
        for file in 0..size.files() {
            let Some(kind) = setup.back_rank(size, file) else {
                continue;
            };
            for color in [Color::White, Color::Black] {
                let geo = pos.geo.clone();
                pos.put(geo.sq(file, geo.home_rank(color)), Piece::new(color, kind));
                pos.put(
                    geo.sq(file, geo.pawn_rank(color)),
                    Piece::new(color, Kind::Pawn),
                );
                if forward.has_guard(size) {
                    let rank = match color {
                        Color::White => geo.home_rank(color) - 1,
                        Color::Black => geo.home_rank(color) + 1,
                    };
                    pos.put(geo.sq(file, rank), Piece::new(color, Kind::Knight));
                }
            }
        }
        pos.castling = 0b1111;
        pos.hash ^= pos.geo.castling_keys[0b1111];
        pos
    }

    pub(crate) fn empty(size: BoardSize, forward: Forward) -> Self {
        let geo = Arc::new(Geometry::new(size, forward.behind(size)));
        let mut cells = vec![Cell::Off; geo.cells()];
        for sq in geo.squares() {
            cells[sq as usize] = Cell::Empty;
        }
        Self {
            rules: Rules::new(size, forward),
            slot: vec![0; cells.len()],
            cells,
            pieces: [vec![], vec![]],
            kings: [NONE; 2],
            side: Color::White,
            castling: 0,
            ep_pawn: NONE,
            quiet: 0,
            hash: 0,
            start_ply: 0,
            undo: vec![],
            geo,
        }
    }

    pub fn size(&self) -> BoardSize {
        self.geo.size()
    }

    pub fn geometry(&self) -> &Geometry {
        &self.geo
    }

    pub fn rules(&self) -> Rules {
        self.rules
    }

    pub fn side(&self) -> Color {
        self.side
    }

    pub fn at(&self, sq: Sq) -> Option<Piece> {
        match self.cells[sq as usize] {
            Cell::Piece(p) => Some(p),
            _ => None,
        }
    }

    pub fn pieces(&self, color: Color) -> &[Sq] {
        &self.pieces[color as usize]
    }

    pub fn king(&self, color: Color) -> Sq {
        self.kings[color as usize]
    }

    /// Equal for equal positions: pieces, side, castling rights, legal en passant.
    pub fn hash(&self) -> u64 {
        self.hash
    }

    /// Half moves since the start of the game.
    pub fn ply(&self) -> u32 {
        self.start_ply + self.undo.len() as u32
    }

    /// The moves made on this `Position`.
    pub fn history(&self) -> impl Iterator<Item = Move> + '_ {
        self.undo.iter().map(|u| u.mv)
    }

    /// The captures made on this `Position`: the place of the move in `history`, the move, and
    /// the piece that it took.
    pub fn captures(&self) -> impl Iterator<Item = (usize, Move, Piece)> + '_ {
        let all = self.undo.iter().enumerate();
        all.filter_map(|(i, u)| Some((i, u.mv, u.captured?)))
    }

    pub(crate) fn put(&mut self, sq: Sq, piece: Piece) {
        debug_assert_eq!(self.cells[sq as usize], Cell::Empty);
        let list = &mut self.pieces[piece.color as usize];
        self.slot[sq as usize] = list.len() as u8;
        list.push(sq);
        self.cells[sq as usize] = Cell::Piece(piece);
        self.hash ^= self.geo.piece_key(piece, sq);
        if piece.kind == Kind::King {
            self.kings[piece.color as usize] = sq;
        }
    }

    fn take(&mut self, sq: Sq) -> Piece {
        let Cell::Piece(piece) = self.cells[sq as usize] else {
            panic!("no piece on {sq}");
        };
        let list = &mut self.pieces[piece.color as usize];
        let slot = self.slot[sq as usize];
        list.swap_remove(slot as usize);
        if let Some(&moved) = list.get(slot as usize) {
            self.slot[moved as usize] = slot;
        }
        self.cells[sq as usize] = Cell::Empty;
        self.hash ^= self.geo.piece_key(piece, sq);
        piece
    }

    fn shift(&mut self, from: Sq, to: Sq) {
        let piece = self.take(from);
        self.put(to, piece);
    }

    fn is_empty(&self, sq: Sq) -> bool {
        self.cells[sq as usize] == Cell::Empty
    }

    fn is(&self, sq: Sq, color: Color, kind: Kind) -> bool {
        self.cells[sq as usize] == Cell::Piece(Piece::new(color, kind))
    }

    /// Does a piece of `by` attack this square?
    pub fn attacked(&self, sq: Sq, by: Color) -> bool {
        let geo = &*self.geo;
        let back = -geo.forward(by);
        if self.is(step(sq, back + 1), by, Kind::Pawn)
            || self.is(step(sq, back - 1), by, Kind::Pawn)
            || geo
                .knight
                .iter()
                .any(|&d| self.is(step(sq, d), by, Kind::Knight))
        {
            return true;
        }
        geo.king.iter().enumerate().any(|(i, &d)| {
            let slider = if i < 4 { Kind::Bishop } else { Kind::Rook };
            let mut to = step(sq, d);
            if self.is(to, by, Kind::King) {
                return true;
            }
            while self.is_empty(to) {
                to = step(to, d);
            }
            matches!(self.cells[to as usize], Cell::Piece(p)
                if p.color == by && (p.kind == slider || p.kind == Kind::Queen))
        })
    }

    /// How many squares a bishop, rook or queen can go to.
    pub(crate) fn reach(&self, from: Sq, kind: Kind) -> u32 {
        let mut n = 0;
        for &d in self.geo.slides(kind) {
            let mut to = step(from, d);
            while self.is_empty(to) {
                n += 1;
                to = step(to, d);
            }
        }
        n
    }

    /// The least valuable piece of `by` that attacks `sq`. Squares in `gone` are empty.
    fn least_attacker(&self, sq: Sq, by: Color, gone: &[Sq]) -> Option<(Sq, Kind)> {
        let geo = &*self.geo;
        let back = -geo.forward(by);
        let there = |at: Sq, kind| self.is(at, by, kind) && !gone.contains(&at);
        let near = |steps: &[i16], kind| {
            let mut at = steps.iter().map(|&d| step(sq, d));
            at.find(|&at| there(at, kind)).map(|at| (at, kind))
        };
        if let Some(found) =
            near(&[back + 1, back - 1], Kind::Pawn).or_else(|| near(&geo.knight, Kind::Knight))
        {
            return Some(found);
        }
        let mut best: Option<(Sq, Kind)> = None;
        for (i, &d) in geo.king.iter().enumerate() {
            let slider = if i < 4 { Kind::Bishop } else { Kind::Rook };
            let mut at = step(sq, d);
            while self.is_empty(at) || gone.contains(&at) {
                at = step(at, d);
            }
            if let Cell::Piece(p) = self.cells[at as usize] {
                if p.color == by
                    && (p.kind == slider || p.kind == Kind::Queen)
                    && best.is_none_or(|b| (p.kind as u8) < b.1 as u8)
                {
                    best = Some((at, p.kind));
                }
            }
        }
        best.or_else(|| near(&geo.king, Kind::King))
    }

    /// What a capture wins or loses after all captures on the same square.
    pub(crate) fn exchange(&self, mv: Move, values: &[i32; 6]) -> i32 {
        let kind = |sq| self.at(sq).map(|p| p.kind);
        let victim = match mv.kind {
            MoveKind::EnPassant => values[Kind::Pawn as usize],
            _ => kind(mv.to).map_or(0, |k| values[k as usize]),
        };
        let mut gone = Vec::with_capacity(16);
        gone.push(mv.from);
        if mv.kind == MoveKind::EnPassant {
            gone.push(self.ep_pawn);
        }
        let mut gains = Vec::with_capacity(16);
        gains.push(victim);
        let mut on_square = kind(mv.from).expect("a piece moves");
        let mut side = self.side.other();
        while let Some((at, k)) = self.least_attacker(mv.to, side, &gone) {
            gains.push(values[on_square as usize] - gains[gains.len() - 1]);
            if on_square == Kind::King {
                break;
            }
            gone.push(at);
            on_square = k;
            side = side.other();
        }
        // Each side can stop when it is better to stop.
        for i in (1..gains.len()).rev() {
            gains[i - 1] = -gains[i].max(-gains[i - 1]);
        }
        gains[0]
    }

    /// Is the side to move in check?
    pub fn in_check(&self) -> bool {
        self.attacked(self.king(self.side), self.side.other())
    }

    pub fn legal_moves(&mut self) -> Vec<Move> {
        let mut moves = Vec::with_capacity(64);
        self.pseudo_moves(&mut moves);
        moves.retain(|&mv| self.is_legal(mv));
        moves
    }

    /// For a move from `pseudo_moves`: is the own king safe after it?
    fn is_legal(&mut self, mv: Move) -> bool {
        let side = self.side;
        self.apply(mv);
        let ok = !self.attacked(self.king(side), side.other());
        self.unmake();
        ok
    }

    /// Adds all moves, also those that leave the own king in check.
    pub(crate) fn pseudo_moves(&self, out: &mut Vec<Move>) {
        self.generate::<true>(out);
    }

    /// `pseudo_moves`, but only captures and promotions.
    pub(crate) fn pseudo_captures(&self, out: &mut Vec<Move>) {
        self.generate::<false>(out);
    }

    fn generate<const QUIET: bool>(&self, out: &mut Vec<Move>) {
        for &from in self.pieces(self.side) {
            let Cell::Piece(piece) = self.cells[from as usize] else {
                unreachable!("the piece list has an empty square");
            };
            match piece.kind {
                Kind::Pawn => self.pawn_moves::<QUIET>(from, out),
                Kind::Knight => self.step_moves::<QUIET>(from, &self.geo.knight, out),
                Kind::King => {
                    self.step_moves::<QUIET>(from, &self.geo.king, out);
                    if QUIET {
                        self.castling_moves(out);
                    }
                }
                kind => self.slide_moves::<QUIET>(from, self.geo.slides(kind), out),
            }
        }
    }

    fn step_moves<const QUIET: bool>(&self, from: Sq, steps: &[i16], out: &mut Vec<Move>) {
        for &d in steps {
            let to = step(from, d);
            match self.cells[to as usize] {
                Cell::Off => {}
                Cell::Piece(p) if p.color == self.side => {}
                Cell::Empty if !QUIET => {}
                _ => out.push(Move::new(from, to, MoveKind::Normal)),
            }
        }
    }

    fn slide_moves<const QUIET: bool>(&self, from: Sq, steps: &[i16], out: &mut Vec<Move>) {
        for &d in steps {
            let mut to = step(from, d);
            while self.is_empty(to) {
                if QUIET {
                    out.push(Move::new(from, to, MoveKind::Normal));
                }
                to = step(to, d);
            }
            if matches!(self.cells[to as usize], Cell::Piece(p) if p.color != self.side) {
                out.push(Move::new(from, to, MoveKind::Normal));
            }
        }
    }

    fn pawn_moves<const QUIET: bool>(&self, from: Sq, out: &mut Vec<Move>) {
        let geo = &*self.geo;
        let forward = geo.forward(self.side);
        let last_rank = geo.last_rank(self.side);
        let mut push = |to: Sq| {
            if geo.rank(to) == last_rank {
                for k in Kind::PROMOTIONS {
                    out.push(Move::new(from, to, MoveKind::Promotion(k)));
                }
            } else {
                out.push(Move::new(from, to, MoveKind::Normal));
            }
        };

        let leap = if geo.rank(from) == geo.pawn_rank(self.side) {
            self.rules.pawn_leap
        } else {
            1
        };
        let mut to = from;
        for _ in 0..leap {
            to = step(to, forward);
            if !self.is_empty(to) {
                break;
            }
            if QUIET || geo.rank(to) == last_rank {
                push(to);
            }
        }
        for to in [step(from, forward - 1), step(from, forward + 1)] {
            if matches!(self.cells[to as usize], Cell::Piece(p) if p.color != self.side) {
                push(to);
            }
        }
        if self.ep_pawn != NONE {
            for to in self.ep_targets(from) {
                out.push(Move::new(from, to, MoveKind::EnPassant));
            }
        }
    }

    /// Where the pawn on `from` can take `ep_pawn`: any square that it passed.
    fn ep_targets(&self, from: Sq) -> impl Iterator<Item = Sq> + '_ {
        let geo = &*self.geo;
        let forward = geo.forward(self.side);
        let start = geo.pawn_rank(self.side.other());
        [step(from, forward - 1), step(from, forward + 1)]
            .into_iter()
            .filter(move |&to| {
                if !self.is_empty(to) || geo.file(to) != geo.file(self.ep_pawn) {
                    return false;
                }
                let (to, pawn) = (geo.rank(to), geo.rank(self.ep_pawn));
                (start < to && to < pawn) || (pawn < to && to < start)
            })
    }

    fn castling_moves(&self, out: &mut Vec<Move>) {
        for king_side in [true, false] {
            if self.castling & castling_bit(self.side, king_side) == 0 {
                continue;
            }
            let king = self.king(self.side);
            let rook = self.geo.rook_home(self.side, king_side);
            let (over, to, mut between) = if king_side {
                (king + 1, king + 2, king + 1..rook)
            } else {
                (king - 1, king - 2, rook + 1..king)
            };
            let enemy = self.side.other();
            // The check on `to` is part of the legal move test.
            if between.all(|sq| self.is_empty(sq))
                && !self.attacked(king, enemy)
                && !self.attacked(over, enemy)
            {
                out.push(Move::new(king, to, MoveKind::Castle));
            }
        }
    }

    /// Makes a move from `pseudo_moves`, but only if it is legal.
    pub(crate) fn try_make(&mut self, mv: Move) -> bool {
        let side = self.side;
        self.apply(mv);
        if self.attacked(self.king(side), side.other()) {
            self.unmake();
            return false;
        }
        self.find_ep(mv);
        true
    }

    /// The side to move does nothing. For the search only. `unmake` takes it back.
    pub(crate) fn make_null(&mut self) {
        self.undo.push(Undo {
            mv: Move::new(NONE, NONE, MoveKind::Normal),
            captured: None,
            castling: self.castling,
            ep_pawn: self.ep_pawn,
            quiet: self.quiet,
            hash: self.hash,
        });
        self.set_ep(NONE);
        // No position from before can be a repetition now.
        self.quiet = 0;
        self.side = self.side.other();
        self.hash ^= self.geo.side_key;
    }

    /// Makes a legal move.
    pub fn make(&mut self, mv: Move) {
        self.apply(mv);
        self.find_ep(mv);
    }

    /// `make`, but does not look if en passant is possible after it.
    fn apply(&mut self, mv: Move) {
        let (castling, ep_pawn, quiet, hash) = (self.castling, self.ep_pawn, self.quiet, self.hash);
        self.set_ep(NONE);
        let captured = match mv.kind {
            MoveKind::EnPassant => Some(self.take(ep_pawn)),
            _ if !self.is_empty(mv.to) => Some(self.take(mv.to)),
            _ => None,
        };
        let mut piece = self.take(mv.from);
        self.quiet = if captured.is_some() || piece.kind == Kind::Pawn {
            0
        } else {
            quiet + 1
        };
        if let MoveKind::Promotion(kind) = mv.kind {
            piece.kind = kind;
        }
        self.put(mv.to, piece);
        if mv.kind == MoveKind::Castle {
            let (from, to) = self.castling_rook(mv);
            self.shift(from, to);
        }
        if self.castling != 0 {
            self.set_castling(self.castling & !(self.rights_of(mv.from) | self.rights_of(mv.to)));
        }
        self.side = self.side.other();
        self.hash ^= self.geo.side_key;
        self.undo.push(Undo {
            mv,
            captured,
            castling,
            ep_pawn,
            quiet,
            hash,
        });
    }

    /// Takes the last move back. Returns it.
    pub fn unmake(&mut self) -> Option<Move> {
        let u = self.undo.pop()?;
        let mv = u.mv;
        self.side = self.side.other();
        if mv.from != NONE {
            if mv.kind == MoveKind::Castle {
                let (from, to) = self.castling_rook(mv);
                self.shift(to, from);
            }
            let mut piece = self.take(mv.to);
            if mv.promotion().is_some() {
                piece.kind = Kind::Pawn;
            }
            self.put(mv.from, piece);
        }
        if let Some(captured) = u.captured {
            let sq = match mv.kind {
                MoveKind::EnPassant => u.ep_pawn,
                _ => mv.to,
            };
            self.put(sq, captured);
        }
        self.castling = u.castling;
        self.ep_pawn = u.ep_pawn;
        self.quiet = u.quiet;
        self.hash = u.hash;
        Some(mv)
    }

    /// From and to for the rook of a castling move.
    fn castling_rook(&self, mv: Move) -> (Sq, Sq) {
        if mv.to > mv.from {
            (mv.from + 3, mv.from + 1)
        } else {
            (mv.from - 4, mv.from - 1)
        }
    }

    /// The castling rights that end when a piece leaves or enters this square.
    fn rights_of(&self, sq: Sq) -> u8 {
        let mut bits = 0;
        for color in [Color::White, Color::Black] {
            for king_side in [true, false] {
                if sq == self.geo.king_home(color) || sq == self.geo.rook_home(color, king_side) {
                    bits |= castling_bit(color, king_side);
                }
            }
        }
        bits
    }

    pub(crate) fn set_castling(&mut self, castling: u8) {
        self.hash ^= self.geo.castling_keys[self.castling as usize];
        self.castling = castling;
        self.hash ^= self.geo.castling_keys[castling as usize];
    }

    fn set_ep(&mut self, pawn: Sq) {
        if self.ep_pawn != NONE {
            self.hash ^= self.geo.ep_key(self.ep_pawn);
        }
        self.ep_pawn = pawn;
        if pawn != NONE {
            self.hash ^= self.geo.ep_key(pawn);
        }
    }

    /// After `mv`: if it was a long pawn move, look if en passant is possible.
    fn find_ep(&mut self, mv: Move) {
        if self.is(mv.to, self.side.other(), Kind::Pawn)
            && self.geo.rank(mv.from).abs_diff(self.geo.rank(mv.to)) > 1
        {
            self.try_ep(mv.to);
        }
    }

    /// Sets `ep_pawn` if there is a legal capture. Else equal positions could
    /// have different hashes.
    pub(crate) fn try_ep(&mut self, pawn: Sq) {
        self.set_ep(pawn);
        let legal = self.pieces(self.side).to_vec().into_iter().any(|from| {
            self.is(from, self.side, Kind::Pawn)
                && self
                    .ep_targets(from)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .any(|to| self.is_legal(Move::new(from, to, MoveKind::EnPassant)))
        });
        if !legal {
            self.set_ep(NONE);
        }
    }

    /// None: the game goes on.
    pub fn outcome(&mut self) -> Option<Outcome> {
        if self.legal_moves().is_empty() {
            return Some(if self.in_check() {
                Outcome::Checkmate(self.side.other())
            } else {
                Outcome::Stalemate
            });
        }
        if self.no_mate_material() {
            Some(Outcome::Material)
        } else if self.repeats() >= 2 {
            Some(Outcome::Repetition)
        } else if self.quiet >= 2 * self.rules.draw_moves {
            Some(Outcome::DrawMoves)
        } else {
            None
        }
    }

    /// How many times this position was on the board before.
    pub fn repeats(&self) -> usize {
        // Only positions since the last capture or pawn move can be equal.
        self.undo
            .iter()
            .rev()
            .take(self.quiet as usize)
            .filter(|u| u.hash == self.hash)
            .count()
    }

    /// Only kings, or kings and one knight, or kings and bishops on one colour.
    pub(crate) fn no_mate_material(&self) -> bool {
        let mut knights = 0;
        let mut bishops = [0, 0];
        for &sq in self.pieces.iter().flatten() {
            match self.at(sq).map(|p| p.kind) {
                Some(Kind::King) | None => {}
                Some(Kind::Knight) => knights += 1,
                Some(Kind::Bishop) => {
                    bishops[(self.geo.file(sq) + self.geo.rank(sq)) as usize % 2] += 1
                }
                _ => return false,
            }
        }
        match knights {
            0 => bishops[0] == 0 || bishops[1] == 0,
            1 => bishops == [0, 0],
            _ => false,
        }
    }

    /// Counts the positions after `depth` half moves.
    pub fn perft(&mut self, depth: u32) -> u64 {
        if depth == 0 {
            return 1;
        }
        let moves = self.legal_moves();
        if depth == 1 {
            return moves.len() as u64;
        }
        let mut n = 0;
        for mv in moves {
            self.make(mv);
            n += self.perft(depth - 1);
            self.unmake();
        }
        n
    }
}
