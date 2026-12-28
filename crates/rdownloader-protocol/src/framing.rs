//! Message framing.
//!
//! - Chrome native messaging: a 32-bit length in native byte order, then UTF-8 JSON.
//! - Socket: newline-delimited JSON with a per-line size limit.

use std::io::{self, Read, Write};

use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt};

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("message of {size} bytes exceeds the {max}-byte limit")]
    TooLarge { size: usize, max: usize },
    #[error("stream ended in the middle of a message")]
    Truncated,
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Reads one Chrome frame. `Ok(None)` means Chrome closed stdin cleanly.
pub fn read_frame(reader: &mut impl Read, max: usize) -> Result<Option<Vec<u8>>, FrameError> {
    let mut len = [0u8; 4];
    let mut filled = 0;
    while filled < 4 {
        match reader.read(&mut len[filled..])? {
            0 if filled == 0 => return Ok(None),
            0 => return Err(FrameError::Truncated),
            n => filled += n,
        }
    }
    let size = u32::from_ne_bytes(len) as usize;
    if size > max {
        return Err(FrameError::TooLarge { size, max });
    }
    let mut body = vec![0u8; size];
    reader.read_exact(&mut body).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            FrameError::Truncated
        } else {
            FrameError::Io(e)
        }
    })?;
    Ok(Some(body))
}

/// Writes one Chrome frame and flushes.
pub fn write_frame(writer: &mut impl Write, body: &[u8], max: usize) -> Result<(), FrameError> {
    if body.len() > max {
        return Err(FrameError::TooLarge {
            size: body.len(),
            max,
        });
    }
    let len = u32::try_from(body.len()).map_err(|_| FrameError::TooLarge {
        size: body.len(),
        max,
    })?;
    writer.write_all(&len.to_ne_bytes())?;
    writer.write_all(body)?;
    writer.flush()?;
    Ok(())
}

/// Reads one newline-terminated line of at most `max` bytes (newline
/// excluded). `Ok(None)` at a clean end of stream.
pub async fn read_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    max: usize,
) -> Result<Option<Vec<u8>>, FrameError> {
    let mut line = Vec::new();
    let limit = u64::try_from(max).unwrap_or(u64::MAX).saturating_add(1);
    let n = (&mut *reader)
        .take(limit)
        .read_until(b'\n', &mut line)
        .await?;
    if n == 0 {
        return Ok(None);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
    } else if line.len() > max {
        return Err(FrameError::TooLarge {
            size: line.len(),
            max,
        });
    } else {
        return Err(FrameError::Truncated);
    }
    Ok(Some(line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_frames_round_trip() {
        let mut buf = Vec::new();
        write_frame(&mut buf, br#"{"id":"1","type":"ping"}"#, 1024).unwrap();
        write_frame(&mut buf, b"{}", 1024).unwrap();
        let mut r = buf.as_slice();
        assert_eq!(
            read_frame(&mut r, 1024).unwrap().unwrap(),
            br#"{"id":"1","type":"ping"}"#
        );
        assert_eq!(read_frame(&mut r, 1024).unwrap().unwrap(), b"{}");
        assert!(read_frame(&mut r, 1024).unwrap().is_none());
    }

    #[test]
    fn oversized_frames_are_rejected_before_reading_the_body() {
        let mut r: &[u8] = &u32::MAX.to_ne_bytes();
        assert!(matches!(
            read_frame(&mut r, 1024),
            Err(FrameError::TooLarge { .. })
        ));
        assert!(matches!(
            write_frame(&mut Vec::new(), &[0; 2048], 1024),
            Err(FrameError::TooLarge { .. })
        ));
    }

    #[test]
    fn truncated_frames_are_errors() {
        let mut r: &[u8] = &[5, 0];
        assert!(matches!(
            read_frame(&mut r, 1024),
            Err(FrameError::Truncated)
        ));
        let mut buf = 10u32.to_ne_bytes().to_vec();
        buf.extend_from_slice(b"abc");
        assert!(matches!(
            read_frame(&mut buf.as_slice(), 1024),
            Err(FrameError::Truncated)
        ));
    }

    #[tokio::test]
    async fn lines_respect_the_limit() {
        let mut r = tokio::io::BufReader::new(&b"short\nthis line is too long\n"[..]);
        assert_eq!(read_line(&mut r, 8).await.unwrap().unwrap(), b"short");
        assert!(matches!(
            read_line(&mut r, 8).await,
            Err(FrameError::TooLarge { .. })
        ));

        let mut eof = tokio::io::BufReader::new(&b""[..]);
        assert!(read_line(&mut eof, 8).await.unwrap().is_none());
        let mut partial = tokio::io::BufReader::new(&b"abc"[..]);
        assert!(matches!(
            read_line(&mut partial, 8).await,
            Err(FrameError::Truncated)
        ));
    }
}
