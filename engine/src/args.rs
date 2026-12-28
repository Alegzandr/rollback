//! Command line options. The settings are in `config.toml`.

/// Given by Windows at startup and after an update, when nobody asked to see Rollback.
pub const BACKGROUND: &str = "--background";

pub const USAGE: &str = "\
Rollback [options]

  --help              show this help
  --background        start without opening the window

For tests:
  --run-for SECONDS   quit after this long
  --watch-picture     report a black or frozen picture, which slows the capture down
  --assume-exclusive  treat any fullscreen program as an exclusive game
  --install-obs       download OBS next to this program, then quit
  --updates-from URL  look for updates there instead of GitHub";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub run_for: Option<u64>,
    pub watch_picture: bool,
    pub assume_exclusive: bool,
    #[allow(dead_code, reason = "for the window, which comes next")]
    pub background: bool,
    pub install_obs: bool,
    pub updates_from: Option<String>,
}

impl Args {
    /// `Ok(None)`: help was requested.
    pub fn parse(mut raw: impl Iterator<Item = String>) -> Result<Option<Self>, String> {
        let mut args = Self::default();
        while let Some(option) = raw.next() {
            match option.as_str() {
                "--run-for" => {
                    let value = raw.next().ok_or("--run-for needs a value")?;
                    args.run_for = Some(value.parse().map_err(|_| format!("invalid number of seconds: {value}"))?);
                }
                "--watch-picture" => args.watch_picture = true,
                BACKGROUND => args.background = true,
                "--install-obs" => args.install_obs = true,
                "--updates-from" => args.updates_from = Some(raw.next().ok_or("--updates-from needs an address")?),
                "--assume-exclusive" => args.assume_exclusive = true,
                "--help" | "-h" => return Ok(None),
                other => return Err(format!("unknown option: {other}")),
            }
        }
        Ok(Some(args))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &[&str]) -> Result<Option<Args>, String> {
        Args::parse(raw.iter().map(|s| s.to_string()))
    }

    #[test]
    fn options_are_read() {
        assert_eq!(parse(&[]), Ok(Some(Args::default())));
        let args = parse(&["--run-for", "3", "--assume-exclusive"]).unwrap().unwrap();
        assert_eq!(args, Args { run_for: Some(3), assume_exclusive: true, ..Args::default() });
        let args = parse(&["--background", "--updates-from", "http://localhost/"]).unwrap().unwrap();
        assert_eq!(args, Args { background: true, updates_from: Some("http://localhost/".into()), ..Args::default() });
        assert_eq!(parse(&["--help"]), Ok(None));
    }

    #[test]
    fn mistakes_are_reported() {
        for raw in [&["--run-for"][..], &["--run-for", "x"], &["--updates-from"], &["--foo"]] {
            assert!(parse(raw).is_err(), "{raw:?}");
        }
    }
}
