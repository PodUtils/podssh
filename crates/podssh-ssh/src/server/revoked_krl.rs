//! The binary KRL of `ssh-keygen -k` (OpenSSH's PROTOCOL.krl, T-1101), read
//! into the set of [`Revoked`] as sshd's `krl.c` reads it: the header, then
//! each section. A certificates section names its CA (none: each CA) and
//! revokes by serial (a list, a range, a bitmap) and by key ID; the other
//! sections revoke plain keys, by blob and by SHA-1 and SHA-256 hash.
//!
//! What sshd refuses, this refuses, the whole file with one line that names
//! the section: a section that ends early or has bytes after its entries, a
//! type that PROTOCOL.krl does not define, a serial 0 or a range that runs
//! backwards, a bitmap that is negative, longer than OpenSSH reads or runs
//! past the last serial, and a critical extension (OpenSSH knows none). A
//! signature section is read past with a line: sshd does not check one, and
//! trusts the file by its owner and its mode, as serve does.

use russh::keys::ssh_encoding::{Decode, Decoder, Encode};
use russh::keys::ssh_key::public::KeyData;

use super::{Revoked, KRL_MAGIC};

/// The one format of PROTOCOL.krl.
const FORMAT_VERSION: u32 = 1;

// The sections of PROTOCOL.krl.
const CERTIFICATES: u8 = 1;
const EXPLICIT_KEY: u8 = 2;
const FINGERPRINT_SHA1: u8 = 3;
const SIGNATURE: u8 = 4;
const FINGERPRINT_SHA256: u8 = 5;
const EXTENSION: u8 = 255;

// The subsections of a certificates section.
const CERT_SERIAL_LIST: u8 = 0x20;
const CERT_SERIAL_RANGE: u8 = 0x21;
const CERT_SERIAL_BITMAP: u8 = 0x22;
const CERT_KEY_ID: u8 = 0x23;
const CERT_EXTENSION: u8 = 0x39;

/// The longest mpint that OpenSSH reads (SSHBUF_MAX_BIGNUM, 16384 bits),
/// so a bitmap names at most 16384 serials.
const MAX_BITMAP: usize = 2048;

/// A reader of the wire forms of RFC 4251, over one section: each read
/// fails where the bytes end.
struct Wire<'a> {
    bytes: &'a [u8],
}

impl<'a> Wire<'a> {
    fn new(bytes: &'a [u8]) -> Wire<'a> {
        Wire { bytes }
    }

    fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if n > self.bytes.len() {
            return Err(format!("ends early: {n} bytes are needed where {} are left", self.bytes.len()));
        }
        let (head, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Ok(head)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, String> {
        let mut four = [0u8; 4];
        four.copy_from_slice(self.take(4)?);
        Ok(u32::from_be_bytes(four))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let mut eight = [0u8; 8];
        eight.copy_from_slice(self.take(8)?);
        Ok(u64::from_be_bytes(eight))
    }

    fn string(&mut self) -> Result<&'a [u8], String> {
        let n = self.u32()?;
        self.take(usize::try_from(n).map_err(|_| format!("names a string of {n} bytes"))?)
    }

    /// A string that holds no NUL, as OpenSSH reads a name or a key ID;
    /// `what` begins the line of one that does.
    fn cstring(&mut self, what: &str) -> Result<&'a [u8], String> {
        let s = self.string()?;
        if s.contains(&0) {
            return Err(format!("{what} holds a NUL byte"));
        }
        Ok(s)
    }

    /// Err where bytes are left after the entries.
    fn done(&self) -> Result<(), String> {
        match self.bytes.len() {
            0 => Ok(()),
            n => Err(format!("has {n} bytes after its entries")),
        }
    }
}

/// The KRL `bytes` of `source`; Err names the section that cannot be read.
pub(super) fn parse(bytes: &[u8], source: &str) -> Result<Revoked, String> {
    let mut revoked = Revoked::empty(source);
    let mut wire = Wire::new(bytes);
    header(&mut wire).map_err(|why| format!("{source}: the KRL's header {why}"))?;
    let (mut n, mut signed) = (0usize, false);
    while !wire.is_empty() {
        n += 1;
        let at = |why: String, kind: u8| format!("{source}: the KRL's section {n} ({}) {why}", label(kind));
        let kind = wire.u8().map_err(|why| at(why, 0))?;
        let body = wire.string().map_err(|why| at(why, kind))?;
        let read = match kind {
            CERTIFICATES => certificates(body, &mut revoked, n),
            EXPLICIT_KEY => blobs(body, 0, &mut revoked, Revoked::add_key),
            FINGERPRINT_SHA1 => blobs(body, 20, &mut revoked, Revoked::add_sha1),
            FINGERPRINT_SHA256 => blobs(body, 32, &mut revoked, Revoked::add_sha256),
            EXTENSION => extension(body, &mut revoked, format!("section {n}")),
            // Its body was the signing key; the signature is a second string.
            SIGNATURE => wire.string().map(|_| signed = true),
            other => Err(format!("is of type {other}, which PROTOCOL.krl does not define")),
        };
        read.map_err(|why| at(why, kind))?;
    }
    if signed {
        revoked.notes.push(format!(
            "{source}: the KRL's signature is not checked: podssh serve, as sshd, trusts the file by its owner and \
             its mode"
        ));
    }
    Ok(revoked)
}

/// The header: the magic, the format, and the fields that OpenSSH reads
/// past (the KRL's version, its date, its flags, a reserved string and its
/// comment).
fn header(wire: &mut Wire<'_>) -> Result<(), String> {
    if wire.take(KRL_MAGIC.len())? != KRL_MAGIC {
        return Err("does not begin with SSHKRL".into());
    }
    let format = wire.u32()?;
    if format != FORMAT_VERSION {
        return Err(format!("is of format {format}, where OpenSSH writes and reads format {FORMAT_VERSION}"));
    }
    for _ in 0..3 {
        wire.u64()?;
    }
    wire.string()?;
    wire.cstring("has a comment that")?;
    Ok(())
}

/// What a section's type is, for a line.
fn label(kind: u8) -> &'static str {
    match kind {
        CERTIFICATES => "certificates",
        EXPLICIT_KEY => "explicit keys",
        FINGERPRINT_SHA1 => "SHA-1 hashes",
        SIGNATURE => "signature",
        FINGERPRINT_SHA256 => "SHA-256 hashes",
        EXTENSION => "extension",
        _ => "of no known type",
    }
}

/// A section of blobs, each of `len` bytes where `len` is not 0.
fn blobs(
    body: &[u8],
    len: usize,
    revoked: &mut Revoked,
    add: fn(&mut Revoked, Vec<u8>) -> Result<(), String>,
) -> Result<(), String> {
    let mut wire = Wire::new(body);
    while !wire.is_empty() {
        let blob = wire.string()?;
        if len != 0 && blob.len() != len {
            return Err(format!("holds a hash of {} bytes, where each is of {len}", blob.len()));
        }
        add(revoked, blob.to_vec())?;
    }
    Ok(())
}

/// An extension, of the KRL or of a certificates section: one that is not
/// critical is passed over with a line; a critical one refuses the KRL, as
/// OpenSSH knows none.
fn extension(body: &[u8], revoked: &mut Revoked, place: String) -> Result<(), String> {
    let mut wire = Wire::new(body);
    let name = String::from_utf8_lossy(wire.cstring("has a name that")?).into_owned();
    let critical = wire.u8()?;
    wire.string()?;
    wire.done()?;
    if critical != 0 {
        return Err(format!("is the critical extension {name:?}, which podssh serve does not know (nor does OpenSSH)"));
    }
    revoked
        .notes
        .push(format!("{}: the KRL's extension {name:?} ({place}) is not critical: passed over", revoked.source));
    Ok(())
}

/// A certificates section: the CA (empty: each CA), a reserved string, then
/// its subsections.
fn certificates(body: &[u8], revoked: &mut Revoked, section: usize) -> Result<(), String> {
    let mut wire = Wire::new(body);
    let ca = wire.string()?;
    wire.string()?;
    let ca = match ca {
        [] => None,
        blob => Some(ca_key(blob)?),
    };
    let mut n = 0usize;
    while !wire.is_empty() {
        n += 1;
        let kind = wire.u8()?;
        let body = wire.string()?;
        subsection(kind, body, &ca, revoked, section, n)
            .map_err(|why| format!("subsection {n} ({}) {why}", sub_label(kind)))?;
    }
    Ok(())
}

/// The blob of a section's CA as sshd compares it: the key read, then
/// written again. A key that does not read refuses the section.
fn ca_key(blob: &[u8]) -> Result<Vec<u8>, String> {
    let mut rest = Decoder::from_bytes(blob)
        .map_err(|e| format!("names a CA key that does not read: {}", podssh_ws::text::said(&e)))?;
    let key = KeyData::decode(&mut rest).map_err(|e| format!("names a CA key that does not read: {e}"))?;
    if !rest.is_finished() {
        return Err(format!("names a CA key with {} bytes after it", rest.remaining_len()));
    }
    key.encode_vec().map_err(|e| format!("names a CA key that cannot be encoded: {e}"))
}

/// What a subsection's type is, for a line.
fn sub_label(kind: u8) -> &'static str {
    match kind {
        CERT_SERIAL_LIST => "serial list",
        CERT_SERIAL_RANGE => "serial range",
        CERT_SERIAL_BITMAP => "serial bitmap",
        CERT_KEY_ID => "key IDs",
        CERT_EXTENSION => "extension",
        _ => "of no known type",
    }
}

fn subsection(
    kind: u8,
    body: &[u8],
    ca: &Option<Vec<u8>>,
    revoked: &mut Revoked,
    section: usize,
    n: usize,
) -> Result<(), String> {
    let mut wire = Wire::new(body);
    match kind {
        CERT_SERIAL_LIST => {
            while !wire.is_empty() {
                let serial = wire.u64()?;
                serials(revoked, ca, serial, serial)?;
            }
        }
        CERT_SERIAL_RANGE => {
            let (low, high) = (wire.u64()?, wire.u64()?);
            serials(revoked, ca, low, high)?;
        }
        CERT_SERIAL_BITMAP => {
            let offset = wire.u64()?;
            bitmap(offset, mpint(wire.string()?)?, revoked, ca)?;
        }
        CERT_KEY_ID => {
            while !wire.is_empty() {
                // ssh-key reads a certificate's key ID as UTF-8; one that is
                // not, here, matches none of those, and is kept, never dropped.
                let id = String::from_utf8_lossy(wire.cstring("has a key ID that")?).into_owned();
                revoked.add_id(ca, id)?;
            }
        }
        CERT_EXTENSION => return extension(body, revoked, format!("section {section}, subsection {n}")),
        other => return Err(format!("is of type {other:#04x}, which PROTOCOL.krl does not define")),
    }
    wire.done()
}

/// Serials low..=high of `ca`, as OpenSSH takes them: never serial 0, which
/// a CA gives a certificate with no serial, and never a range backwards.
fn serials(revoked: &mut Revoked, ca: &Option<Vec<u8>>, low: u64, high: u64) -> Result<(), String> {
    if low == 0 {
        return Err("revokes serial 0, which OpenSSH refuses: a CA gives it to each certificate with no serial".into());
    }
    if low > high {
        return Err(format!("holds the range {low}-{high}, whose start is past its end"));
    }
    revoked.add_serials(ca, low, high)
}

/// The bytes of a bitmap's mpint as OpenSSH reads it: not negative, at most
/// [`MAX_BITMAP`] bytes after a leading zero, its leading zeros dropped.
fn mpint(bytes: &[u8]) -> Result<&[u8], String> {
    if bytes.first().is_some_and(|b| b & 0x80 != 0) {
        return Err("holds a bitmap that is a negative mpint".into());
    }
    if bytes.len() > MAX_BITMAP + 1 || (bytes.len() == MAX_BITMAP + 1 && bytes[0] != 0) {
        return Err(format!("holds a bitmap of {} bytes, past the {MAX_BITMAP} that OpenSSH reads", bytes.len()));
    }
    let start = bytes.iter().position(|&b| b != 0).unwrap_or(bytes.len());
    Ok(&bytes[start..])
}

/// A bitmap whose bit N (of the number, from its lowest bit) revokes the
/// serial offset + N: each run of set bits is one range.
fn bitmap(offset: u64, bits: &[u8], revoked: &mut Revoked, ca: &Option<Vec<u8>>) -> Result<(), String> {
    // The leading zeros are gone, so the first byte holds the highest bit.
    let count = match bits.first() {
        None => return Ok(()),
        Some(first) => (bits.len() - 1) * 8 + (8 - first.leading_zeros() as usize),
    };
    // Each bit of the 16384 at most is a u64, so the cast cannot lose one.
    if offset.checked_add(count as u64 - 1).is_none() {
        return Err(format!("holds a bitmap from serial {offset} that runs past serial {}", u64::MAX));
    }
    let set = |n: usize| (bits[bits.len() - 1 - n / 8] >> (n % 8)) & 1 == 1;
    let mut n = 0;
    while n < count {
        if !set(n) {
            n += 1;
            continue;
        }
        let start = n;
        while n < count && set(n) {
            n += 1;
        }
        serials(revoked, ca, offset + start as u64, offset + (n - 1) as u64)?;
    }
    Ok(())
}
