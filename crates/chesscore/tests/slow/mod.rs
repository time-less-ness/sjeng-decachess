//! A second set of rules, simple and slow. It shares no code with the real one:
//! coordinates in place of an array with a border, a new board for each move,
//! and a king capture test for check.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Slow {
    pub files: i32,
    pub ranks: i32,
    pub leap: i32,
    /// Empty ranks, or knights, behind the pieces at the start.
    pub behind: i32,
    /// (file, rank) from 0. Capital letters are white.
    pub board: BTreeMap<(i32, i32), char>,
    pub white: bool,
    pub rights: Vec<char>,
    /// The squares that a pawn just passed, and the pawn.
    pub passed: Vec<(i32, i32)>,
    pub passer: (i32, i32),
}

/// From, to, promotion letter (small).
pub type Mv = ((i32, i32), (i32, i32), Option<char>);

pub fn name(m: Mv) -> String {
    let sq = |(f, r): (i32, i32)| format!("{}{}", (b'a' + f as u8) as char, r + 1);
    let promo = m.2.map(String::from).unwrap_or_default();
    format!("{}{}{promo}", sq(m.0), sq(m.1))
}

impl Slow {
    pub fn from_fen(fen: &str, leap: i32, behind: i32) -> Self {
        let f: Vec<&str> = fen.split(' ').collect();
        let rows: Vec<&str> = f[0].split('/').collect();
        let mut s = Slow {
            files: 0,
            ranks: rows.len() as i32,
            leap,
            behind,
            board: BTreeMap::new(),
            white: f[1] == "w",
            rights: f[2].chars().filter(|&c| c != '-').collect(),
            passed: vec![],
            passer: (0, 0),
        };
        for (i, row) in rows.iter().enumerate() {
            let (mut file, mut num) = (0, String::new());
            for c in row.chars() {
                if c.is_ascii_digit() {
                    num.push(c);
                    continue;
                }
                file += num.parse::<i32>().unwrap_or(0);
                num.clear();
                s.board.insert((file, s.ranks - 1 - i as i32), c);
                file += 1;
            }
            s.files = file + num.parse::<i32>().unwrap_or(0);
        }
        if f[3] != "-" {
            let file = (f[3].as_bytes()[0] - b'a') as i32;
            let (start, dir) = if s.white {
                (s.ranks - 2 - behind, -1)
            } else {
                (1 + behind, 1)
            };
            let mut r = start + dir;
            while !s.board.contains_key(&(file, r)) {
                s.passed.push((file, r));
                r += dir;
            }
            s.passed.sort();
            s.passer = (file, r);
        }
        s
    }

    fn mine(&self, c: char) -> bool {
        c.is_ascii_uppercase() == self.white
    }

    /// All moves with no look at checks and with no castling.
    fn raw(&self) -> Vec<Mv> {
        let mut out = vec![];
        for (&from, &c) in self.board.iter().filter(|(_, &c)| self.mine(c)) {
            for f in 0..self.files {
                for r in 0..self.ranks {
                    let to = (f, r);
                    if to == from || self.board.get(&to).is_some_and(|&t| self.mine(t)) {
                        continue;
                    }
                    if self.reaches(from, to, c) {
                        let end = if self.white { self.ranks - 1 } else { 0 };
                        if c.eq_ignore_ascii_case(&'p') && r == end {
                            out.extend("qrbn".chars().map(|p| (from, to, Some(p))));
                        } else {
                            out.push((from, to, None));
                        }
                    }
                }
            }
        }
        out
    }

    fn reaches(&self, from: (i32, i32), to: (i32, i32), c: char) -> bool {
        let (df, dr) = (to.0 - from.0, to.1 - from.1);
        let (af, ar) = (df.abs(), dr.abs());
        let clear = || {
            (1..af.max(ar)).all(|i| {
                !self
                    .board
                    .contains_key(&(from.0 + i * df.signum(), from.1 + i * dr.signum()))
            })
        };
        match c.to_ascii_lowercase() {
            'n' => af * ar == 2,
            'k' => af.max(ar) == 1,
            'b' => af == ar && clear(),
            'r' => af * ar == 0 && clear(),
            'q' => (af == ar || af * ar == 0) && clear(),
            'p' => {
                let (dir, start) = if self.white {
                    (1, 1 + self.behind)
                } else {
                    (-1, self.ranks - 2 - self.behind)
                };
                let full = self.board.contains_key(&to);
                let ahead = dr * dir;
                if af == 0 {
                    let most = if from.1 == start { self.leap } else { 1 };
                    !full && ahead >= 1 && ahead <= most && clear()
                } else {
                    af == 1 && ahead == 1 && (full || self.passed.contains(&to))
                }
            }
            _ => unreachable!(),
        }
    }

    fn after(&self, (from, to, promo): Mv) -> Slow {
        let mut s = self.clone();
        let c = s.board.remove(&from).unwrap();
        let pawn = c.eq_ignore_ascii_case(&'p');
        if pawn && self.passed.contains(&to) {
            s.board.remove(&self.passer);
        }
        s.board.insert(
            to,
            match promo {
                Some(p) if self.white => p.to_ascii_uppercase(),
                Some(p) => p,
                None => c,
            },
        );
        if c.eq_ignore_ascii_case(&'k') && (to.0 - from.0).abs() == 2 {
            let (rook, land) = if to.0 > from.0 {
                (from.0 + 3, from.0 + 1)
            } else {
                (from.0 - 4, from.0 - 1)
            };
            let r = s.board.remove(&(rook, from.1)).unwrap();
            s.board.insert((land, from.1), r);
        }
        // A right stays only while king and rook have never moved.
        s.rights.retain(|&x| {
            let (k, r) = self.homes(x);
            ![from, to].contains(&k) && ![from, to].contains(&r)
        });
        s.passed.clear();
        s.passer = (0, 0);
        if pawn && (to.1 - from.1).abs() > 1 {
            let (lo, hi) = (from.1.min(to.1), from.1.max(to.1));
            s.passed = (lo + 1..hi).map(|r| (from.0, r)).collect();
            s.passer = to;
        }
        s.white = !s.white;
        s
    }

    /// King and rook squares of a castling right.
    fn homes(&self, right: char) -> ((i32, i32), (i32, i32)) {
        let r = if right.is_ascii_uppercase() {
            self.behind
        } else {
            self.ranks - 1 - self.behind
        };
        let k = self.files / 2;
        let rook = if right.eq_ignore_ascii_case(&'k') {
            k + 3
        } else {
            k - 4
        };
        ((k, r), (rook, r))
    }

    /// Can the side to move take the king?
    fn takes_king(&self) -> bool {
        let king = if self.white { 'k' } else { 'K' };
        let (&at, _) = self.board.iter().find(|(_, &c)| c == king).unwrap();
        self.board
            .iter()
            .any(|(&from, &c)| self.mine(c) && self.reaches(from, at, c))
    }

    pub fn in_check(&self) -> bool {
        let mut s = self.clone();
        s.white = !s.white;
        s.passed.clear();
        s.takes_king()
    }

    pub fn moves(&self) -> Vec<(Mv, Slow)> {
        let mut out: Vec<_> = self.raw().into_iter().map(|m| (m, self.after(m))).collect();
        out.retain(|(_, s)| !s.takes_king());
        for &right in &self.rights {
            if right.is_ascii_uppercase() != self.white || self.in_check() {
                continue;
            }
            let (k, rook) = self.homes(right);
            let d = (rook.0 - k.0).signum();
            let empty =
                (k.0.min(rook.0) + 1..k.0.max(rook.0)).all(|f| !self.board.contains_key(&(f, k.1)));
            let one = (k, (k.0 + d, k.1), None);
            let two = (k, (k.0 + 2 * d, k.1), None);
            if empty && !self.after(one).takes_king() && !self.after(two).takes_king() {
                out.push((two, self.after(two)));
            }
        }
        out
    }

    pub fn perft(&self, depth: u32) -> u64 {
        if depth == 0 {
            return 1;
        }
        self.moves().iter().map(|(_, s)| s.perft(depth - 1)).sum()
    }
}
