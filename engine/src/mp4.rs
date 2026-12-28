//! Tells a finished MP4 file from one whose writing was cut.

use std::io::{Read, Seek, SeekFrom};

use anyhow::{Context, Result, ensure};

/// A box is a 4-byte size, a 4-byte name, then its content. While a hybrid MP4 is written, its
/// `moov` box, which describes the video, comes first. It is last once the file is finished.
pub fn check_finished(file: &mut (impl Read + Seek), end: u64) -> Result<()> {
    let (mut position, mut finished, mut has_media) = (0, false, false);
    while position < end {
        let mut header = [0; 16];
        file.seek(SeekFrom::Start(position))?;
        file.read_exact(&mut header[..8]).context("the file is cut")?;
        let size = match u32::from_be_bytes(header[..4].try_into()?) {
            1 => {
                file.read_exact(&mut header[8..]).context("the file is cut")?;
                u64::from_be_bytes(header[8..].try_into()?)
            }
            size => size.into(),
        };
        ensure!(size >= 8 && size <= end - position, "the file is cut");
        has_media |= &header[4..8] == b"mdat";
        finished = has_media && &header[4..8] == b"moov";
        position += size;
    }
    ensure!(finished, "the file was not finished");
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn make(name: &[u8; 4], content: &[u8]) -> Vec<u8> {
        [&(content.len() as u32 + 8).to_be_bytes()[..], name, content].concat()
    }

    #[test]
    fn only_finished_files_pass() {
        let (mdat, moov) = (make(b"mdat", &[9; 100]), make(b"moov", &[1; 20]));
        let check = |parts: &[&[u8]]| {
            let data = parts.concat();
            check_finished(&mut Cursor::new(&data), data.len() as u64)
        };
        // 64-bit size, for clips over 4 GB.
        let large = [&1u32.to_be_bytes()[..], b"mdat", &116u64.to_be_bytes(), &[9; 100]].concat();

        assert!(check(&[&mdat, &moov]).is_ok());
        assert!(check(&[&large, &moov]).is_ok());
        assert!(check(&[]).is_err());
        assert!(check(&[&moov]).is_err());
        assert!(check(&[&moov, &mdat]).is_err());
        assert!(check(&[&mdat, &moov[..20]]).is_err());
        assert!(check(&[&moov, &mdat[..50]]).is_err());
    }
}
