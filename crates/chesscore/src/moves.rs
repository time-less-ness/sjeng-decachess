use crate::{Kind, Sq};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MoveKind {
    Normal,
    /// `from` and `to` are the king's.
    Castle,
    EnPassant,
    Promotion(Kind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Move {
    pub from: Sq,
    pub to: Sq,
    pub kind: MoveKind,
}

impl Move {
    pub(crate) fn new(from: Sq, to: Sq, kind: MoveKind) -> Self {
        Self { from, to, kind }
    }

    pub fn promotion(self) -> Option<Kind> {
        match self.kind {
            MoveKind::Promotion(k) => Some(k),
            _ => None,
        }
    }
}
