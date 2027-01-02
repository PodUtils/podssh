//! One small far file in two round trips (T-1309): a look at it and its open,
//! then its bytes, a second look and its close, sent together.

use podssh_ssh::sftp::{sums, FileAttributes, OpenFlags, Sftp, SftpError};
use sha2::{Digest, Sha256};

use super::super::digest::{self, Sum};
use super::super::link::Meter;
use super::super::transfer::Side;
use super::Not;

/// A file whose bytes are here.
#[derive(Debug)]
pub(in crate::cp) struct Fetched {
    pub path: String,
    pub data: Vec<u8>,
    pub sum: Sum,
    /// What the server told of it before its bytes came, and after.
    pub attrs: FileAttributes,
    /// How the far digest was taken, once it was compared.
    pub how: Option<String>,
}

pub(in crate::cp) async fn fetch(sftp: &Sftp, path: &str, largest: u64, meter: &Meter) -> Result<Fetched, Not> {
    let far = |e: SftpError| Not::of(e, Side::Source);
    let (seen, opened) =
        tokio::join!(sftp.stat(path), sftp.open_file(path, OpenFlags::READ, FileAttributes::default()));
    let file = opened.map_err(far)?;
    let plain = |attrs: &FileAttributes| attrs.is_regular() && attrs.size.is_some_and(|size| size <= largest);
    let attrs = match seen {
        Ok(attrs) if plain(&attrs) => attrs,
        odd => {
            let _ = sftp.close(&file).await;
            return Err(odd.map_or_else(far, |_| Not::plain("not a small regular file")));
        }
    };
    let size = attrs.size.unwrap_or(0);
    if let Some(spent) = meter.spent(size) {
        let _ = sftp.close(&file).await;
        return Err(Not::Again(spent));
    }
    super::super::rate::take(size).await;
    let own = sftp.has(sums::SHA256);
    let asked = async {
        match own {
            true => sftp.sums(&file, 0, size + 1, 0).await,
            false => Ok(None),
        }
    };
    // One byte more than it had shows a file that grew (T-267).
    let (read, asked, after, closed) =
        tokio::join!(sftp.read(&file, 0, size as u32 + 1), asked, sftp.fstat(&file), sftp.close(&file));
    let data = read.map_err(far)?.unwrap_or_default();
    let (asked, after) = (asked.map_err(far)?, after.map_err(far)?);
    closed.map_err(far)?;
    if data.len() as u64 != size || (after.size, after.mtime) != (attrs.size, attrs.mtime) {
        return Err(Not::plain("it changed while it was read"));
    }
    let sum: Sum = Sha256::digest(&data).into();
    let how = match (own, asked.and_then(|r| r.sums.first().copied())) {
        (true, Some(there)) if there == sum => Some(digest::BY_REQUEST.to_string()),
        (true, _) => return Err(Not::plain("the digests differ")),
        (false, _) => None,
    };
    Ok(Fetched { path: path.to_string(), data, sum, attrs, how })
}
