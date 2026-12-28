//! Command line options, temporary: `config.toml` replaces them at step 3.

use crate::capture::Method;

pub const USAGE: &str = "\
Rollback [options]

  --method NAME       dxgi, wgc, window, bitblt or all (default: all)
  --duration SECONDS  length of each file (default: 10)
  --delay SECONDS     wait before starting (default: 5)
  --help              show this help";

const ALL: [Method; 4] = [Method::Dxgi, Method::Wgc, Method::Window, Method::Bitblt];

#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    /// Never empty.
    pub methods: Vec<Method>,
    pub duration: u64,
    pub delay: u64,
}

impl Args {
    /// `Ok(None)`: help was requested.
    pub fn parse(mut raw: impl Iterator<Item = String>) -> Result<Option<Self>, String> {
        let mut args = Self { methods: ALL.to_vec(), duration: 10, delay: 5 };
        while let Some(option) = raw.next() {
            let mut value = || raw.next().ok_or_else(|| format!("{option} needs a value"));
            match option.as_str() {
                "--method" => {
                    args.methods = match value()?.as_str() {
                        "dxgi" => vec![Method::Dxgi],
                        "wgc" => vec![Method::Wgc],
                        "window" => vec![Method::Window],
                        "bitblt" => vec![Method::Bitblt],
                        "all" => ALL.to_vec(),
                        other => return Err(format!("unknown method: {other}")),
                    }
                }
                "--duration" => {
                    args.duration = seconds(&value()?)?;
                    if args.duration == 0 {
                        return Err("--duration must be at least 1".into());
                    }
                }
                "--delay" => args.delay = seconds(&value()?)?,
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
    fn defaults_test_every_method() {
        let args = parse(&[]).unwrap().unwrap();
        assert_eq!(args, Args { methods: ALL.to_vec(), duration: 10, delay: 5 });
    }

    #[test]
    fn options_override_defaults() {
        let args = parse(&["--method", "wgc", "--duration", "3", "--delay", "0"]).unwrap().unwrap();
        assert_eq!(args, Args { methods: vec![Method::Wgc], duration: 3, delay: 0 });
    }

    #[test]
    fn mistakes_are_reported() {
        for raw in [&["--duration"][..], &["--duration", "0"], &["--duration", "x"], &["--method", "game"], &["--foo"]]
        {
            assert!(parse(raw).is_err(), "{raw:?}");
        }
        assert_eq!(parse(&["--help"]), Ok(None));
    }
}
