//! Command line options, temporary: `config.toml` replaces them at step 3.

pub const USAGE: &str = "\
Rollback [options]

  --duration SECONDS  length of the file (default: 10)
  --delay SECONDS     wait before starting (default: 5)
  --assume-exclusive  for tests: treat any fullscreen program as an exclusive game
  --help              show this help";

#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    pub duration: u64,
    pub delay: u64,
    pub assume_exclusive: bool,
}

impl Args {
    /// `Ok(None)`: help was requested.
    pub fn parse(mut raw: impl Iterator<Item = String>) -> Result<Option<Self>, String> {
        let mut args = Self { duration: 10, delay: 5, assume_exclusive: false };
        while let Some(option) = raw.next() {
            let mut value = || raw.next().ok_or_else(|| format!("{option} needs a value"));
            match option.as_str() {
                "--duration" => {
                    args.duration = seconds(&value()?)?;
                    if args.duration == 0 {
                        return Err("--duration must be at least 1".into());
                    }
                }
                "--delay" => args.delay = seconds(&value()?)?,
                "--assume-exclusive" => args.assume_exclusive = true,
                "--help" | "-h" => return Ok(None),
                other => return Err(format!("unknown option: {other}")),
            }
        }
        Ok(Some(args))
    }
}

fn seconds(text: &str) -> Result<u64, String> {
    text.parse().map_err(|_| format!("invalid number of seconds: {text}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(raw: &[&str]) -> Result<Option<Args>, String> {
        Args::parse(raw.iter().map(|s| s.to_string()))
    }

    #[test]
    fn defaults() {
        let args = parse(&[]).unwrap().unwrap();
        assert_eq!(args, Args { duration: 10, delay: 5, assume_exclusive: false });
    }

    #[test]
    fn options_override_defaults() {
        let args = parse(&["--duration", "3", "--delay", "0"]).unwrap().unwrap();
        assert_eq!(args, Args { duration: 3, delay: 0, assume_exclusive: false });
    }

    #[test]
    fn mistakes_are_reported() {
        for raw in [&["--duration"][..], &["--duration", "0"], &["--duration", "x"], &["--foo"]] {
            assert!(parse(raw).is_err(), "{raw:?}");
        }
        assert_eq!(parse(&["--help"]), Ok(None));
    }
}
