use chesscore::BoardSize;

use crate::thoughts::Show;

/// What comes after `--` on the Godot command line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args {
    /// --size=12x10
    pub size: BoardSize,
    /// --shot=FILE: save a picture and stop.
    pub shot: Option<String>,
    /// --top: from straight above, with no perspective.
    pub top: bool,
    /// --old: the camera of the old picture, for `make compare`.
    pub old: bool,
    /// --turn=X,Y: start as after a mouse move of X, Y pixels.
    pub turn: (f32, f32),
    /// --moves=e2e4,e9e7: two humans, and these moves are made. For pictures.
    pub moves: Vec<String>,
    /// --choose=e2: this piece is chosen.
    pub choose: Option<String>,
    /// --ask=new, --ask=promotion or --ask=help: this question is open.
    pub ask: Option<String>,
    /// --thinking=off, subtle or full. With --shot, the computer thinks in the picture.
    pub thinking: Option<Show>,
    /// --bare: no panel.
    pub bare: bool,
    /// --self-test: play a little with a robot mouse, and stop.
    pub self_test: bool,
    /// --pieces=Round: start with this piece set.
    pub pieces: Option<String>,
    /// --after=3: the picture is from 3 seconds after the last of --moves.
    pub after: Option<f32>,
    /// --zoom=2: start nearer.
    pub zoom: Option<f32>,
}

impl Args {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut out = Self::default();
        for arg in args {
            let bad = |why: &dyn std::fmt::Display| format!("{arg}: {why}");
            match arg.split_once('=').unwrap_or((&arg, "")) {
                ("--size", v) => out.size = v.parse().map_err(|e| bad(&e))?,
                ("--shot", v) if !v.is_empty() => out.shot = Some(v.into()),
                ("--top", "") => out.top = true,
                ("--old", "") => out.old = true,
                ("--moves", v) if !v.is_empty() => {
                    out.moves = v.split(',').map(String::from).collect()
                }
                ("--choose", v) if !v.is_empty() => out.choose = Some(v.into()),
                ("--ask", "new" | "promotion" | "help") => {
                    out.ask = arg.split_once('=').map(|(_, v)| v.into())
                }
                ("--thinking", v) => {
                    let show = Show::ALL.into_iter().find(|s| s.name() == v);
                    out.thinking = Some(show.ok_or_else(|| bad(&"must be off, subtle or full"))?);
                }
                ("--bare", "") => out.bare = true,
                ("--self-test", "") => out.self_test = true,
                ("--turn", v) => {
                    let (x, y) = v.split_once(',').ok_or_else(|| bad(&"must be X,Y"))?;
                    let num = |s: &str| s.parse().map_err(|e| bad(&e));
                    out.turn = (num(x)?, num(y)?);
                }
                ("--pieces", v) if !v.is_empty() => out.pieces = Some(v.into()),
                ("--after", v) => match v.parse() {
                    Ok(s) if s >= 0.0 => out.after = Some(s),
                    _ => return Err(bad(&"must be seconds")),
                },
                ("--zoom", v) => match v.parse() {
                    Ok(z) if z > 0.0 => out.zoom = Some(z),
                    _ => return Err(bad(&"must be a number above 0")),
                },
                _ => return Err(format!("unknown argument: {arg}")),
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Args, String> {
        Args::parse(text.split_whitespace().map(String::from))
    }

    #[test]
    fn reads_all() {
        let a =
            parse("--size=12x10 --shot=/tmp/a=b.png --top --old --turn=10,-5 --zoom=2").unwrap();
        assert_eq!(a.size.to_string(), "12x10");
        assert_eq!(a.shot.as_deref(), Some("/tmp/a=b.png"));
        assert!(a.top && a.old && a.turn == (10.0, -5.0) && a.zoom == Some(2.0));
        assert_eq!(parse("").unwrap(), Args::default());
    }

    #[test]
    fn reads_the_ones_for_the_game() {
        let a =
            parse("--moves=e2e4,e9e7 --choose=d2 --ask=new --bare --self-test --thinking=subtle --pieces=Wood --after=1.5")
                .unwrap();
        assert_eq!((a.pieces.as_deref(), a.after), (Some("Wood"), Some(1.5)));
        assert_eq!(a.thinking, Some(Show::Subtle));
        assert_eq!(a.moves, ["e2e4", "e9e7"]);
        assert_eq!(
            (a.choose.as_deref(), a.ask.as_deref()),
            (Some("d2"), Some("new"))
        );
        assert!(a.bare && a.self_test);
    }

    #[test]
    fn refuses_bad_ones() {
        for s in [
            "--size=11x10",
            "--foo",
            "--turn=1",
            "--zoom=0",
            "--shot",
            "--top=1",
            "--ask=foo",
            "--thinking=1",
            "--moves",
            "--pieces",
            "--after=-1",
        ] {
            assert!(parse(s).is_err(), "{s}");
        }
    }
}
