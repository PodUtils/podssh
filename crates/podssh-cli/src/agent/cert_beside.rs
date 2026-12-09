//! The certificate beside a key file, in the agent (T-1197, T-1200). The
//! agent keeps a certificate that `ssh-add` gave with its key under the
//! certificate's own blob, so a removal of the plain key leaves it.
//! `ssh-add -d FILE` removes both and `ssh-add FILE` adds both; `remove` and
//! `add` do the same with `FILE-cert.pub`. The client of russh sends a plain
//! key only, so the certified key goes as a frame written here.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use podssh_ssh::russh::keys::ssh_encoding::Encode;
use podssh_ssh::russh::keys::ssh_key::{public::KeyData, Certificate, PrivateKey};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zeroize::Zeroizing;

/// The agent protocol's numbers of this request and its two answers.
const REMOVE_IDENTITY: u8 = 18;
const ADD_IDENTITY: u8 = 17;
const ADD_ID_CONSTRAINED: u8 = 25;
const CONSTRAIN_LIFETIME: u8 = 1;
const SUCCESS: u8 = 6;
const FAILURE: u8 = 5;
/// No certificate is larger; a file that is larger is no certificate.
const MOST: u64 = 64 * 1024;
const LIMIT: Duration = Duration::from_secs(30);

/// What the removal of one certificate came to.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Removed,
    /// The agent does not hold it: said by FAILURE, and no error, as `ssh-add -d` leaves it.
    NotHeld,
}

/// The certificate in the file at `path`, or one line of why not.
pub(super) fn read(path: &Path) -> Result<Certificate, String> {
    // The one opener of key files: a pipe with no writer is refused, not waited on (T-1194).
    let file = podssh_ssh::key_text::open(path).map_err(|e| podssh_ws::text::said(&e))?;
    let mut text = String::new();
    file.take(MOST + 1).read_to_string(&mut text).map_err(|e| podssh_ws::text::said(&e))?;
    if text.len() as u64 > MOST {
        return Err(format!("larger than {} KiB, which no certificate is", MOST / 1024));
    }
    Certificate::from_openssh(text.trim()).map_err(|_| "it is not an OpenSSH certificate".to_string())
}

/// The `FILE-cert.pub` beside a key file, and what to say of it. `Ok(None)`:
/// there is none, which is no error. `Err`: one line of why it is left,
/// ending in `left` ("not removed", "not added").
pub(super) fn beside(file: &Path, key: &KeyData, left: &str) -> Result<Option<(PathBuf, Certificate)>, String> {
    let mut name = file.as_os_str().to_owned();
    name.push("-cert.pub");
    let path = PathBuf::from(name);
    if !path.exists() {
        return Ok(None);
    }
    let cert = read(&path).map_err(|why| format!("{}: {why}: {left}", path.display()))?;
    // A certificate of another key is not this key's to remove.
    if cert.public_key() != key {
        return Err(format!("{} is a certificate of another key: {left}", path.display()));
    }
    Ok(Some((path, cert)))
}

/// One request and its one-byte answer, within `LIMIT`; Err is one line of
/// why the answer did not come.
async fn ask<S: AsyncReadExt + AsyncWriteExt + Unpin>(stream: &mut S, body: &[u8]) -> Result<u8, String> {
    let asked = async {
        stream.write_all(&(body.len() as u32).to_be_bytes()).await?;
        stream.write_all(body).await?;
        stream.flush().await?;
        let mut length = [0u8; 4];
        stream.read_exact(&mut length).await?;
        // An answer is one byte; a longer one is read to its end and judged by its first.
        let length = u32::from_be_bytes(length) as usize;
        if length == 0 || length > 4096 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "an answer of a wrong size"));
        }
        let mut answer = vec![0u8; length];
        stream.read_exact(&mut answer).await?;
        Ok(answer[0])
    };
    match tokio::time::timeout(LIMIT, asked).await {
        Err(_) => Err(format!("the agent did not answer within {} s", LIMIT.as_secs())),
        Ok(Err(e)) => Err(format!("the agent did not answer: {}", podssh_ws::text::said(&e))),
        Ok(Ok(answer)) => Ok(answer),
    }
}

fn put_string(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u32).to_be_bytes());
    out.extend_from_slice(value);
}

/// Ask the agent at the other end of `stream` to forget `cert`; Err is one
/// line of why the answer did not come.
pub(super) async fn remove<S: AsyncReadExt + AsyncWriteExt + Unpin>(
    stream: &mut S,
    cert: &Certificate,
) -> Result<Outcome, String> {
    let blob = cert.to_bytes().map_err(|e| podssh_ws::text::said(&e))?;
    let mut body = vec![REMOVE_IDENTITY];
    put_string(&mut body, &blob);
    match ask(stream, &body).await? {
        SUCCESS => Ok(Outcome::Removed),
        FAILURE => Ok(Outcome::NotHeld),
        _ => Err("the agent's answer is not one of the agent protocol".into()),
    }
}

/// The request that adds `key` as certified by `cert` (PROTOCOL.agent): the
/// certificate's type and blob, then the private fields that the public
/// part does not repeat, then the comment, then a lifetime if given.
/// The frame holds the private key: each buffer of it is wiped on drop.
fn add_frame(key: &PrivateKey, cert: &Certificate, lifetime: Option<u32>) -> Result<Zeroizing<Vec<u8>>, String> {
    fn said(e: impl std::fmt::Display) -> String {
        podssh_ws::text::said(&e)
    }
    let mut plain = Zeroizing::new(Vec::new());
    key.key_data().encode(&mut *plain).map_err(said)?;
    // The public part, as the private encoding begins with it: the agent's server
    // reads the same prefix back (Ed25519 repeats its public key, so only the name).
    let public = cert.public_key();
    let mut prefix = Vec::new();
    match public {
        KeyData::Ed25519(_) => public.algorithm().as_str().encode(&mut prefix).map_err(said)?,
        KeyData::Rsa(rsa) => {
            public.algorithm().as_str().encode(&mut prefix).map_err(said)?;
            rsa.n().encode(&mut prefix).map_err(said)?;
            rsa.e().encode(&mut prefix).map_err(said)?;
        }
        _ => public.encode(&mut prefix).map_err(said)?,
    }
    if plain.len() < prefix.len() {
        return Err("its private key has no form that a certificate takes".into());
    }
    let mut body = Zeroizing::new(vec![if lifetime.is_some() { ADD_ID_CONSTRAINED } else { ADD_IDENTITY }]);
    put_string(&mut body, cert.algorithm().to_certificate_type().as_bytes());
    put_string(&mut body, &cert.to_bytes().map_err(said)?);
    body.extend_from_slice(&plain[prefix.len()..]);
    put_string(&mut body, key.comment().as_bytes());
    if let Some(seconds) = lifetime {
        body.push(CONSTRAIN_LIFETIME);
        body.extend_from_slice(&seconds.to_be_bytes());
    }
    Ok(body)
}

/// Ask the agent to hold `key` with `cert`, as `ssh-add FILE` does; Err is
/// one line of why it did not.
pub(super) async fn add<S: AsyncReadExt + AsyncWriteExt + Unpin>(
    stream: &mut S,
    key: &PrivateKey,
    cert: &Certificate,
    lifetime: Option<u32>,
) -> Result<(), String> {
    let body = add_frame(key, cert, lifetime)?;
    match ask(stream, &body).await? {
        SUCCESS => Ok(()),
        FAILURE => Err("the agent refused it".into()),
        _ => Err("the agent's answer is not one of the agent protocol".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use podssh_ssh::russh::keys::ssh_key::{certificate, Algorithm, PrivateKey};

    fn certified(key: &PrivateKey) -> Certificate {
        let mut rng = rand::rng();
        let ca = PrivateKey::random(&mut rng, Algorithm::Ed25519).unwrap();
        let mut builder = certificate::Builder::new_with_random_nonce(&mut rng, key.public_key(), 0, u64::MAX).unwrap();
        builder.key_id("k").unwrap();
        builder.valid_principal("someone").unwrap();
        builder.sign(&ca).unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        // A pid alone is not unique across PID namespaces.
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("podssh-certrm-{name}-{}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A certificate beside the key file is found; one of another key is
    /// left with a line; a missing one is no error (T-1197).
    #[test]
    fn the_certificate_beside_a_key_file_is_found_by_its_key() {
        let mut rng = rand::rng();
        let key = PrivateKey::random(&mut rng, Algorithm::Ed25519).unwrap();
        let other = PrivateKey::random(&mut rng, Algorithm::Ed25519).unwrap();
        let dir = scratch("beside");
        let file = dir.join("u1");
        assert_eq!(beside(&file, key.public_key().key_data(), "not removed").unwrap(), None);
        let cert_path = dir.join("u1-cert.pub");
        std::fs::write(&cert_path, certified(&key).to_openssh().unwrap()).unwrap();
        let (path, cert) = beside(&file, key.public_key().key_data(), "not removed").unwrap().unwrap();
        assert_eq!(path, cert_path);
        assert_eq!(cert.public_key(), key.public_key().key_data());
        let why = beside(&file, other.public_key().key_data(), "not removed").unwrap_err();
        assert!(why.contains("another key") && why.contains("not removed"), "{why}");
        std::fs::write(&cert_path, "not a certificate\n").unwrap();
        let why = beside(&file, key.public_key().key_data(), "not removed").unwrap_err();
        assert!(why.contains("not an OpenSSH certificate"), "{why}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The request names the certificate's blob, and each answer reads as
    /// removed, not held, or a failure of the protocol.
    #[tokio::test]
    async fn the_request_carries_the_certificate_blob_and_the_answer_is_read() {
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let cert = certified(&key);
        let blob = cert.to_bytes().unwrap();
        for (reply, want) in [(SUCCESS, Ok(Outcome::Removed)), (FAILURE, Ok(Outcome::NotHeld))] {
            let (mut client, mut agent) = tokio::io::duplex(8192);
            let blob = blob.clone();
            let peer = tokio::spawn(async move {
                let mut length = [0u8; 4];
                agent.read_exact(&mut length).await.unwrap();
                let mut body = vec![0u8; u32::from_be_bytes(length) as usize];
                agent.read_exact(&mut body).await.unwrap();
                assert_eq!(body[0], REMOVE_IDENTITY);
                assert_eq!(&body[1..5], &(blob.len() as u32).to_be_bytes());
                assert_eq!(&body[5..], &blob[..]);
                agent.write_all(&[0, 0, 0, 1, reply]).await.unwrap();
            });
            assert_eq!(remove(&mut client, &cert).await, want);
            peer.await.unwrap();
        }
        let (mut client, agent) = tokio::io::duplex(8192);
        drop(agent);
        let why = remove(&mut client, &cert).await.unwrap_err();
        assert!(why.starts_with("the agent did not answer"), "{why}");
    }

    /// The frame of a certified key holds the blob and the private fields
    /// that the certificate does not repeat, and ends with the comment.
    #[test]
    fn the_frame_of_a_certified_key_has_the_blob_the_secret_and_the_comment() {
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let cert = certified(&key);
        let frame = add_frame(&key, &cert, None).unwrap();
        assert_eq!(frame[0], ADD_IDENTITY);
        let blob = cert.to_bytes().unwrap();
        let name = cert.algorithm().to_certificate_type();
        let head = 1 + 4 + name.len() + 4;
        assert_eq!(&frame[head..head + blob.len()], &blob[..]);
        // pk and sk of Ed25519 (4 + 32, 4 + 64), then the empty comment.
        assert_eq!(frame.len(), head + blob.len() + 36 + 68 + 4);
        let timed = add_frame(&key, &cert, Some(60)).unwrap();
        assert_eq!(timed[0], ADD_ID_CONSTRAINED);
        assert_eq!(&timed[timed.len() - 5..], &[CONSTRAIN_LIFETIME, 0, 0, 0, 60]);
    }
}
