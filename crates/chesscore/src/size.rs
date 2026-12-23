use std::{fmt, str::FromStr};

/// Board size: files x ranks, 8 to 26 each. Files are even, so that the
/// pieces can stand in the centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoardSize {
    files: u8,
    ranks: u8,
}

impl BoardSize {
    pub const MIN: u8 = 8;
    /// Files have the names a to z.
    pub const MAX: u8 = 26;

    pub fn new(files: u8, ranks: u8) -> Result<Self, SizeError> {
        let ok = Self::MIN..=Self::MAX;
        if !ok.contains(&files) || !ok.contains(&ranks) {
            return Err(SizeError::Range);
        }
        if !files.is_multiple_of(2) {
            return Err(SizeError::OddFiles);
        }
        Ok(Self { files, ranks })
    }

    pub fn files(self) -> u8 {
        self.files
    }

    pub fn ranks(self) -> u8 {
        self.ranks
    }
}

impl Default for BoardSize {
    fn default() -> Self {
        Self {
            files: 10,
            ranks: 10,
        }
    }
}

impl fmt::Display for BoardSize {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}x{}", self.files, self.ranks)
    }
}

impl FromStr for BoardSize {
    type Err = SizeError;

    fn from_str(s: &str) -> Result<Self, SizeError> {
        let (files, ranks) = s.split_once('x').ok_or(SizeError::Format)?;
        let num = |t: &str| t.parse().map_err(|_| SizeError::Format);
        Self::new(num(files)?, num(ranks)?)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeError {
    Format,
    Range,
    OddFiles,
}

impl fmt::Display for SizeError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Format => write!(f, "size must be FILESxRANKS, for example 12x10"),
            Self::Range => write!(
                f,
                "files and ranks must be {} to {}",
                BoardSize::MIN,
                BoardSize::MAX
            ),
            Self::OddFiles => write!(f, "the number of files must be even"),
        }
    }
}

impl std::error::Error for SizeError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints() {
        for s in ["8x8", "10x10", "12x10", "14x18", "8x9", "26x26"] {
            assert_eq!(s.parse::<BoardSize>().unwrap().to_string(), s);
        }
        assert_eq!(BoardSize::default().to_string(), "10x10");
    }

    #[test]
    fn refuses_bad_sizes() {
        for (s, e) in [
            ("", SizeError::Format),
            ("10", SizeError::Format),
            ("10x", SizeError::Format),
            ("10x10x10", SizeError::Format),
            ("300x10", SizeError::Format),
            ("6x8", SizeError::Range),
            ("8x28", SizeError::Range),
            ("11x10", SizeError::OddFiles),
        ] {
            assert_eq!(s.parse::<BoardSize>(), Err(e), "{s}");
        }
    }
}
