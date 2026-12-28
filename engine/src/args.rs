//! Command line options. The settings are in `config.toml`.

use crate::encoders::Codec;

pub const USAGE: &str = "\
Rollback [options]

  --background        do not open the interface, when Windows starts for example
  --help              show this help

For tests:
  --run-for SECONDS   quit after this long
  --watch-picture     report a black or frozen picture, which slows the capture down
  --assume-exclusive  treat any fullscreen program as an exclusive game
  --assume-hdr        record as if the screen were in HDR
  --codec NAME        only use av1, hevc or h264";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub background: bool,
    pub run_for: Option<u64>,
    pub watch_picture: bool,
    pub assume_exclusive: bool,
    pub assume_hdr: bool,
    pub codec: Option<Codec>,
}

impl Args {
    /// `Ok(None)`: help was requested.
    pub fn parse(mut raw: impl Iterator<Item = String>) -> Result<Option<Self>, String> {
        let mut args = Self::default();
        while let Some(option) = raw.next() {
            match option.as_str() {
                "--background" => args.background = true,
                "--run-for" => {
                    let value = raw.next().ok_or("--run-for needs a value")?;
                    args.run_for = Some(value.parse().map_err(|_| format!("invalid number of seconds: {value}"))?);
                }
                "--watch-picture" => args.watch_picture = true,
                "--assume-exclusive" => args.assume_exclusive = true,
                "--assume-hdr" => args.assume_hdr = true,
                "--codec" => args.codec = Some(raw.next().ok_or("--codec needs a value")?.parse()?),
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
        let args = parse(&["--run-for", "3", "--assume-exclusive", "--codec", "av1"]).unwrap().unwrap();
        assert_eq!(args, Args { run_for: Some(3), assume_exclusive: true, codec: Some(Codec::Av1), ..Args::default() });
        assert_eq!(parse(&["--help"]), Ok(None));
    }

    #[test]
    fn mistakes_are_reported() {
        for raw in [&["--run-for"][..], &["--run-for", "x"], &["--codec", "mpeg"], &["--foo"]] {
            assert!(parse(raw).is_err(), "{raw:?}");
        }
    }
}
