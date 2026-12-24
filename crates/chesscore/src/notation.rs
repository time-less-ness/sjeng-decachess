//! FEN for all board sizes, and moves as text ("e2e4", "Nf3").
//!
//! FEN differences: empty squares are a number of one or two digits, and the
//! en passant square is the first square that the pawn passed.

use std::fmt;

use crate::position::castling_bit;
use crate::{BoardSize, Color, Forward, Kind, Move, MoveKind, Outcome, Piece, Position, Sq};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FenError(String);

impl fmt::Display for FenError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "bad FEN: {}", self.0)
    }
}

impl std::error::Error for FenError {}

fn bad<T>(why: impl Into<String>) -> Result<T, FenError> {
    Err(FenError(why.into()))
}

const RIGHTS: [(char, Color, bool); 4] = [
    ('K', Color::White, true),
    ('Q', Color::White, false),
    ('k', Color::Black, true),
    ('q', Color::Black, false),
];

impl Position {
    /// The board size comes from the text. The rules are the usual ones for it.
    pub fn from_fen(fen: &str) -> Result<Self, FenError> {
        Self::from_fen_with(fen, Forward::Full)
    }

    /// For a game that did not start at full distance. The text does not tell this, but
    /// castling and the first pawn moves need it.
    pub fn from_fen_with(fen: &str, forward: Forward) -> Result<Self, FenError> {
        let mut fields = fen.split_whitespace();
        let Some(board) = fields.next() else {
            return bad("empty");
        };
        let mut rows = board
            .split('/')
            .map(parse_row)
            .collect::<Result<Vec<_>, _>>()?;
        rows.reverse();
        let files = rows[0].len();
        if rows.iter().any(|r| r.len() != files) {
            return bad("the ranks have different lengths");
        }
        let size = match (u8::try_from(files), u8::try_from(rows.len())) {
            (Ok(f), Ok(r)) => BoardSize::new(f, r).map_err(|e| FenError(e.to_string()))?,
            _ => return bad("the board is too large"),
        };

        let mut pos = Self::empty(size, forward);
        let geo = pos.geo.clone();
        for (rank, row) in rows.iter().enumerate() {
            for (file, piece) in row.iter().enumerate() {
                let Some(piece) = *piece else { continue };
                if piece.kind == Kind::Pawn && (rank == 0 || rank == rows.len() - 1) {
                    return bad("a pawn on the first or last rank");
                }
                if pos.pieces(piece.color).len() == u8::MAX as usize {
                    return bad("too many pieces");
                }
                pos.put(geo.sq(file as u8, rank as u8), piece);
            }
        }
        for color in [Color::White, Color::Black] {
            let king = Piece::new(color, Kind::King);
            let kings = pos
                .pieces(color)
                .iter()
                .filter(|&&sq| pos.at(sq) == Some(king));
            if kings.count() != 1 {
                return bad("each side must have one king");
            }
        }

        match fields.next().unwrap_or("w") {
            "w" => {}
            "b" => {
                pos.side = Color::Black;
                pos.hash ^= geo.side_key;
            }
            s => return bad(format!("side {s}")),
        }
        if pos.attacked(pos.king(pos.side.other()), pos.side) {
            return bad("the side that moved last is in check");
        }

        let mut castling = 0;
        for c in fields.next().unwrap_or("-").chars().filter(|&c| c != '-') {
            let Some(&(_, color, king_side)) = RIGHTS.iter().find(|r| r.0 == c) else {
                return bad(format!("castling {c}"));
            };
            let rook = Piece::new(color, Kind::Rook);
            if pos.king(color) != geo.king_home(color)
                || pos.at(geo.rook_home(color, king_side)) != Some(rook)
            {
                return bad(format!("castling {c}: king or rook is not at home"));
            }
            castling |= castling_bit(color, king_side);
        }
        // The hash of a new position has the key for "no rights" left out.
        pos.hash ^= geo.castling_keys[0];
        pos.set_castling(castling);

        match fields.next().unwrap_or("-") {
            "-" => {}
            text => {
                let Some(sq) = pos.parse_sq(text) else {
                    return bad(format!("en passant square {text}"));
                };
                match pos.leaped_pawn(geo.file(sq)) {
                    Some(pawn) => pos.try_ep(pawn),
                    None => return bad(format!("no en passant pawn for {text}")),
                }
            }
        }

        let quiet = fields.next().unwrap_or("0").parse::<u16>();
        let number = fields.next().unwrap_or("1").parse::<u32>();
        let (Ok(quiet), Ok(number)) = (quiet, number) else {
            return bad("move counters");
        };
        pos.quiet = quiet.min(10_000);
        pos.start_ply = number.clamp(1, 1_000_000) * 2 - 2 + pos.side as u32;
        Ok(pos)
    }

    /// The enemy pawn on this file that can have made a long first move just now.
    fn leaped_pawn(&self, file: u8) -> Option<Sq> {
        let enemy = self.side.other();
        let start = self.geo.pawn_rank(enemy);
        let rank_after = |n: u8| match enemy {
            Color::White => start + n,
            Color::Black => start - n,
        };
        if self.at(self.geo.sq(file, start)).is_some() {
            return None;
        }
        for n in 1..=self.rules.pawn_leap {
            let sq = self.geo.sq(file, rank_after(n));
            if let Some(p) = self.at(sq) {
                return (n > 1 && p == Piece::new(enemy, Kind::Pawn)).then_some(sq);
            }
        }
        None
    }

    pub fn fen(&self) -> String {
        let size = self.size();
        let mut s = String::new();
        for rank in (0..size.ranks()).rev() {
            let mut empty = 0;
            for file in 0..size.files() {
                match self.at(self.geo.sq(file, rank)) {
                    None => empty += 1,
                    Some(p) => {
                        if empty > 0 {
                            s += &empty.to_string();
                            empty = 0;
                        }
                        s.push(p.letter());
                    }
                }
            }
            if empty > 0 {
                s += &empty.to_string();
            }
            s.push(if rank > 0 { '/' } else { ' ' });
        }
        s.push(match self.side {
            Color::White => 'w',
            Color::Black => 'b',
        });
        s.push(' ');
        if self.castling == 0 {
            s.push('-');
        }
        for (c, color, king_side) in RIGHTS {
            if self.castling & castling_bit(color, king_side) != 0 {
                s.push(c);
            }
        }
        s.push(' ');
        if self.ep_pawn == 0 {
            s.push('-');
        } else {
            let rank = match self.side {
                Color::White => self.geo.pawn_rank(Color::Black) - 1,
                Color::Black => self.geo.pawn_rank(Color::White) + 1,
            };
            s += &self.sq_name(self.geo.sq(self.geo.file(self.ep_pawn), rank));
        }
        s + &format!(" {} {}", self.quiet, self.ply() / 2 + 1)
    }

    pub fn sq_name(&self, sq: Sq) -> String {
        format!("{}{}", self.file_name(sq), self.geo.rank(sq) + 1)
    }

    fn file_name(&self, sq: Sq) -> char {
        (b'a' + self.geo.file(sq)) as char
    }

    pub fn parse_sq(&self, text: &str) -> Option<Sq> {
        let file = text.bytes().next()?.checked_sub(b'a')?;
        let digits = text.get(1..)?;
        if digits.starts_with(['0', '+']) {
            return None;
        }
        let rank = digits.parse::<u8>().ok()?.checked_sub(1)?;
        (file < self.size().files() && rank < self.size().ranks()).then(|| self.geo.sq(file, rank))
    }

    /// From and to: "e2e4", "a9a10q".
    pub fn move_name(&self, mv: Move) -> String {
        let mut s = self.sq_name(mv.from) + &self.sq_name(mv.to);
        if let Some(k) = mv.promotion() {
            s.push(k.letter().to_ascii_lowercase());
        }
        s
    }

    /// Reads a legal move in the form of `move_name`.
    pub fn parse_move(&mut self, text: &str) -> Option<Move> {
        self.legal_moves()
            .into_iter()
            .find(|&mv| self.move_name(mv) == text)
    }

    /// The usual short form of a legal move: "Nbd2", "exd5", "O-O", "a10=Q#".
    pub fn san(&mut self, mv: Move) -> String {
        let mut s = String::new();
        let kind = self.at(mv.from).expect("a legal move").kind;
        let takes = mv.kind == MoveKind::EnPassant || self.at(mv.to).is_some();
        if mv.kind == MoveKind::Castle {
            s += if mv.to > mv.from { "O-O" } else { "O-O-O" };
        } else {
            if kind != Kind::Pawn {
                s.push(kind.letter());
                s += &self.which_piece(mv);
            } else if takes {
                s.push(self.file_name(mv.from));
            }
            if takes {
                s.push('x');
            }
            s += &self.sq_name(mv.to);
            if let Some(k) = mv.promotion() {
                s.push('=');
                s.push(k.letter());
            }
        }
        self.make(mv);
        if self.in_check() {
            let mate = matches!(self.outcome(), Some(Outcome::Checkmate(_)));
            s.push(if mate { '#' } else { '+' });
        }
        self.unmake();
        s
    }

    /// File, rank or both, if other pieces of this kind can go to the same square.
    fn which_piece(&mut self, mv: Move) -> String {
        let piece = self.at(mv.from);
        let others: Vec<Sq> = self
            .legal_moves()
            .into_iter()
            .filter(|m| m.to == mv.to && m.from != mv.from && self.at(m.from) == piece)
            .map(|m| m.from)
            .collect();
        let geo = &*self.geo;
        if others.is_empty() {
            String::new()
        } else if others.iter().all(|&o| geo.file(o) != geo.file(mv.from)) {
            self.file_name(mv.from).to_string()
        } else if others.iter().all(|&o| geo.rank(o) != geo.rank(mv.from)) {
            (geo.rank(mv.from) + 1).to_string()
        } else {
            self.sq_name(mv.from)
        }
    }
}

fn parse_row(text: &str) -> Result<Vec<Option<Piece>>, FenError> {
    let mut row = vec![];
    let mut number = 0;
    for c in text.chars() {
        if let Some(d) = c.to_digit(10) {
            number = number * 10 + d as usize;
            if number > BoardSize::MAX as usize {
                return bad("a rank is too long");
            }
            continue;
        }
        let Some(piece) = Piece::from_letter(c) else {
            return bad(format!("piece {c}"));
        };
        row.resize(row.len() + number, None);
        number = 0;
        row.push(Some(piece));
    }
    row.resize(row.len() + number, None);
    Ok(row)
}
