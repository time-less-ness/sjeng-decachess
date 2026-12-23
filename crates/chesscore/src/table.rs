use crate::{Kind, Move, MoveKind};

/// What a stored score means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Bound {
    None,
    Exact,
    /// The real score is this or more.
    Lower,
    /// The real score is this or less.
    Upper,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    key: u64,
    mv: u32,
    pub score: i16,
    pub depth: i8,
    pub bound: Bound,
}

const EMPTY: Entry = Entry {
    key: 0,
    mv: 0,
    score: 0,
    depth: 0,
    bound: Bound::None,
};

impl Entry {
    pub fn mv(&self) -> Option<Move> {
        unpack(self.mv)
    }
}

/// Positions that the search has seen (the transposition table).
pub struct Table {
    entries: Vec<Entry>,
}

impl Table {
    /// The size is a little under `mb` megabytes, or equal.
    pub fn new(mb: usize) -> Self {
        let n = (mb.max(1) << 20) / std::mem::size_of::<Entry>();
        let n = 1 << n.ilog2();
        Self {
            entries: vec![EMPTY; n],
        }
    }

    pub fn clear(&mut self) {
        self.entries.fill(EMPTY);
    }

    fn slot(&self, key: u64) -> usize {
        key as usize & (self.entries.len() - 1)
    }

    pub(crate) fn get(&self, key: u64) -> Option<Entry> {
        let e = self.entries[self.slot(key)];
        (e.key == key && e.bound != Bound::None).then_some(e)
    }

    pub(crate) fn put(&mut self, key: u64, mv: Option<Move>, score: i32, depth: i32, bound: Bound) {
        let slot = self.slot(key);
        let old = &mut self.entries[slot];
        let same = old.key == key;
        // Keep a much deeper result for the same position.
        if same && bound != Bound::Exact && depth + 3 < old.depth as i32 {
            return;
        }
        let mv = match mv {
            Some(mv) => pack(mv),
            None if same => old.mv,
            None => 0,
        };
        *old = Entry {
            key,
            mv,
            score: score as i16,
            depth: depth as i8,
            bound,
        };
    }
}

/// 10 bits from, 10 bits to, then the kind.
fn pack(mv: Move) -> u32 {
    let kind = match mv.kind {
        MoveKind::Normal => 0,
        MoveKind::Castle => 1,
        MoveKind::EnPassant => 2,
        MoveKind::Promotion(k) => 3 + k as u32,
    };
    mv.from as u32 | (mv.to as u32) << 10 | kind << 20
}

fn unpack(bits: u32) -> Option<Move> {
    if bits == 0 {
        return None;
    }
    let kind = match bits >> 20 {
        0 => MoveKind::Normal,
        1 => MoveKind::Castle,
        2 => MoveKind::EnPassant,
        k => MoveKind::Promotion(Kind::ALL[k as usize - 3]),
    };
    let sq = |b: u32| (b & 0x3FF) as u16;
    Some(Move::new(sq(bits), sq(bits >> 10), kind))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Position;

    #[test]
    fn moves_stay_the_same_on_the_largest_board() {
        let mut pos = Position::new("26x26".parse().unwrap());
        for mv in pos.legal_moves() {
            assert_eq!(unpack(pack(mv)), Some(mv));
        }
        for kind in Kind::PROMOTIONS.map(MoveKind::Promotion) {
            for kind in [kind, MoveKind::Castle, MoveKind::EnPassant] {
                let mv = Move::new(897, 867, kind);
                assert_eq!(unpack(pack(mv)), Some(mv));
            }
        }
        assert_eq!(std::mem::size_of::<Entry>(), 16);
    }
}
