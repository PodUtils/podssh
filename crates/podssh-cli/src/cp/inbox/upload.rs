//! The write of one inbox file over SFTP (T-1172): the private directories,
//! the room (the session's total bound, the host's free space), the bytes
//! into a side file, and a rename onto the stored name, so that a broken
//! upload leaves nothing under it.

use podssh_ssh::sftp::{FileAttributes, OpenFlags, Sftp, SftpError};
use podssh_ssh::Log;
use tokio::io::{AsyncRead, AsyncReadExt};

use super::name;
use super::Request;
use crate::cp::transfer::{self, Failed, Side};
use crate::exitmap::Fault;

/// What a free disk must hold beyond the file.
const RESERVE: u64 = 1 << 20;

/// A file that is in the inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    /// The absolute path on the host.
    pub path: String,
    pub bytes: u64,
}

fn dest(e: SftpError) -> Failed {
    transfer::from_sftp(e, Side::Destination)
}

fn cant(why: String) -> Failed {
    Failed::new(Fault::CantCreate, why)
}

/// Whether a directory's mode lets another user in: any bit of group or
/// others, or a mode the server did not give.
pub fn open_to_others(permissions: Option<u32>) -> bool {
    permissions.is_none_or(|p| p & 0o077 != 0)
}

/// The directory of `path`, made when missing with mode 0700 and never
/// through a link. With `private`, a mode that lets others in is set back to
/// 0700, or the upload is refused.
async fn ensure_dir(sftp: &Sftp, path: &str, private: bool) -> Result<(), Failed> {
    let mode = || FileAttributes { permissions: Some(0o700), ..FileAttributes::default() };
    if let Err(first) = sftp.mkdir(path, mode()).await {
        // There already (a second upload at once), or a refusal.
        match sftp.lstat(path).await {
            Ok(a) if a.is_dir() => {}
            Ok(_) => return Err(cant(format!("{path}: there, and no directory (a link is never followed)"))),
            Err(_) => return Err(dest(first)),
        }
    }
    if !private {
        return Ok(());
    }
    let attrs = sftp.lstat(path).await.map_err(dest)?;
    if !attrs.is_dir() {
        return Err(cant(format!("{path}: no directory (a link is never followed)")));
    }
    if open_to_others(attrs.permissions) {
        sftp.setstat(path, mode()).await.map_err(|e| {
            cant(format!("{path}: not private, and its mode cannot be set: {}", podssh_ws::text::said(&e)))
        })?;
    }
    Ok(())
}

/// The session's directory, each part made: its absolute path.
async fn prepare(sftp: &Sftp, home: &str, session: &str) -> Result<String, Failed> {
    let mut path = home.trim_end_matches('/').to_string();
    let parts: Vec<&str> = name::ROOT.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        path = format!("{path}/{part}");
        // Our own two directories are private; `.podssh` may be the
        // user's, and its mode stays.
        ensure_dir(sftp, &path, i > 0).await?;
    }
    path = format!("{path}/{session}");
    ensure_dir(sftp, &path, true).await?;
    Ok(path)
}

/// The bytes that the session's directory holds now.
async fn used(sftp: &Sftp, dir: &str) -> Result<u64, Failed> {
    let entries = sftp.read_dir(dir).await.map_err(dest)?;
    Ok(entries
        .iter()
        .filter(|e| e.name != "." && e.name != "..")
        .fold(0u64, |n, e| n.saturating_add(e.attrs.size.unwrap_or(0))))
}

/// Room for `bytes`: the session's total bound, then the host's free space
/// where the server can say it (`statvfs@openssh.com`).
async fn room(sftp: &Sftp, dir: &str, have: u64, bytes: u64, req: &Request, log: &Log) -> Result<(), Failed> {
    if have.saturating_add(bytes) > req.total {
        return Err(cant(format!("the inbox holds {have} bytes, and {bytes} more pass --inbox-total {}", req.total)));
    }
    match sftp.statvfs(dir).await {
        Ok(v) => {
            let free = v.available.saturating_mul(v.unit);
            if free < bytes.saturating_add(RESERVE) {
                return Err(cant(format!("the host's disk has {free} bytes free, and the file is {bytes}")));
            }
        }
        Err(e) => log.verbose(&format!("the free space of the host is not known: {}", podssh_ws::text::said(&e))),
    }
    Ok(())
}

/// Put the bytes of `reader` in the session's inbox as a file named after
/// `req.name`; `known` is their count when it is known, to check the room
/// first.
pub async fn put(
    sftp: &Sftp,
    req: &Request,
    reader: &mut (dyn AsyncRead + Unpin + Send),
    known: Option<u64>,
    log: &Log,
) -> Result<Stored, Failed> {
    let home = sftp.realpath(".").await.map_err(dest)?;
    let dir = prepare(sftp, &home, &req.session).await?;
    let have = used(sftp, &dir).await?;
    if let Some(n) = known {
        room(sftp, &dir, have, n, req, log).await?;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis().min(u64::MAX as u128) as u64);
    let nonce = rand::random::<u32>();
    let (stored, side) =
        (format!("{dir}/{}", name::stored(stamp, nonce, &req.name)), format!("{dir}/{}", name::partial(stamp, nonce)));
    let new = FileAttributes { permissions: Some(0o600), ..FileAttributes::default() };
    let flags = OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE;
    let file = sftp.open_file(&side, flags, new).await.map_err(dest)?;
    let left = req.total.saturating_sub(have);
    let wrote = async {
        let mut buf = vec![0u8; sftp.write_len().clamp(1, 255 * 1024) as usize];
        let mut at = 0u64;
        loop {
            let n = reader.read(&mut buf).await.map_err(|e| {
                Failed::new(Fault::NoInput, format!("reading the bytes: {}", podssh_ws::text::said(&e)))
            })?;
            if n == 0 {
                return Ok(at);
            }
            at += n as u64;
            // A stream of no known size is bounded as it goes.
            if at > req.max {
                return Err(Failed::new(Fault::Usage, format!("more than --inbox-max {} bytes", req.max)));
            }
            if at > left {
                return Err(cant(format!("more than the room left under --inbox-total {}", req.total)));
            }
            sftp.write(&file, at - n as u64, &buf[..n]).await.map_err(|e| transfer::write_failed(&side, e))?;
        }
    }
    .await;
    let done = match wrote {
        Ok(bytes) => sftp.fsync(&file).await.and(sftp.close(&file).await).map(|()| bytes).map_err(dest),
        Err(e) => Err(e),
    };
    let finished = match done {
        Ok(bytes) => sftp.rename(&side, &stored).await.map(|()| bytes).map_err(dest),
        Err(e) => Err(e),
    };
    match finished {
        Ok(bytes) => Ok(Stored { path: native(&stored), bytes }),
        Err(e) => {
            // Nothing stays under either name; each step may fail on a
            // broken session, and the first failure is the one to say.
            let _ = sftp.close(&file).await;
            let _ = sftp.remove(&side).await;
            Err(e)
        }
    }
}

/// The path as the host's own programs take it: OpenSSH's SFTP server on
/// Windows names `C:/x` as `/C:/x`, which no Windows program opens. Only the
/// printed path changes; SFTP keeps the server's form.
fn native(path: &str) -> String {
    let b = path.as_bytes();
    let drive = b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':';
    if drive && (b.len() == 3 || b[3] == b'/') {
        path[1..].to_string()
    } else {
        path.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drive_of_windows_loses_the_slash_that_sftp_puts_before_it() {
        for (sftp, shown) in [
            ("/C:/Users/u/.podssh/inbox/t1/a", "C:/Users/u/.podssh/inbox/t1/a"),
            ("/d:", "d:"),
            ("/home/u/.podssh/inbox/t1/a", "/home/u/.podssh/inbox/t1/a"),
            ("/C:x", "/C:x"),
            ("/1:/x", "/1:/x"),
            ("C:/x", "C:/x"),
            ("/", "/"),
        ] {
            assert_eq!(native(sftp), shown, "{sftp:?}");
        }
    }

    #[test]
    fn a_mode_that_lets_others_in_is_not_private() {
        for (mode, open) in [
            (Some(0o700), false),
            (Some(0o40700), false),
            (Some(0o750), true),
            (Some(0o705), true),
            (Some(0o777), true),
            (None, true),
        ] {
            assert_eq!(open_to_others(mode), open, "{mode:?}");
        }
    }
}
