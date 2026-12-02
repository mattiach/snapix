//! Commands from the command line, forwarded by a second instance to the running one.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Start a capture (as the global shortcut does).
    Capture,
    /// Capture the last selected region again (the overlay opens if there is none, or if the
    /// monitors changed since).
    Repeat,
    /// End the running instance.
    Quit,
    /// Started again without arguments (double click on the exe, Start menu): the running
    /// instance shows that it is there. Not a command-line flag.
    Activate,
    /// Debug builds only: lose the GPU device on purpose (the recovery test).
    LoseGpu,
}

impl Command {
    pub fn as_str(self) -> &'static str {
        match self {
            Command::Capture => "capture",
            Command::Repeat => "repeat",
            Command::Quit => "quit",
            Command::Activate => "activate",
            Command::LoseGpu => "lose-gpu",
        }
    }

    pub fn parse(s: &str) -> Option<Command> {
        match s {
            "capture" => Some(Command::Capture),
            "repeat" => Some(Command::Repeat),
            "quit" => Some(Command::Quit),
            "activate" => Some(Command::Activate),
            "lose-gpu" => Some(Command::LoseGpu),
            _ => None,
        }
    }

    /// `--capture` / `--repeat` / `--quit`; no argument = None (just start, or do nothing if
    /// already running).
    /// Unknown arguments are an error, so a typo is not silently ignored.
    pub fn from_args<I: IntoIterator<Item = String>>(args: I) -> Result<Option<Command>, String> {
        let mut cmd = None;
        for a in args {
            let c = a
                .strip_prefix("--")
                .and_then(Command::parse)
                .filter(|c| *c != Command::Activate)
                .ok_or_else(|| format!("unknown argument '{a}'"))?;
            if cmd.replace(c).is_some() {
                return Err("only one command at a time".into());
            }
        }
        Ok(cmd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Result<Option<Command>, String> {
        Command::from_args(a.iter().map(|s| s.to_string()))
    }

    #[test]
    fn command_line() {
        assert_eq!(args(&[]), Ok(None));
        assert_eq!(args(&["--capture"]), Ok(Some(Command::Capture)));
        assert_eq!(args(&["--quit"]), Ok(Some(Command::Quit)));
        assert_eq!(args(&["--repeat"]), Ok(Some(Command::Repeat)));
        assert!(args(&["--captur"]).is_err());
        assert!(args(&["capture"]).is_err());
        assert!(args(&["--capture", "--quit"]).is_err());
        assert!(args(&["--activate"]).is_err(), "internal, not a flag");
        for c in [Command::Capture, Command::Repeat, Command::Quit, Command::Activate] {
            assert_eq!(Command::parse(c.as_str()), Some(c));
        }
    }
}
