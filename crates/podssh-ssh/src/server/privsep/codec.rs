//! The one request that serve's helper takes (T-1074), and its replies: a
//! strict format with a bound on each part, read with no trust in its
//! writer.
//!
//! A request is one datagram of a `SOCK_SEQPACKET` socket, its descriptors
//! beside it (`SCM_RIGHTS`). Its head is twelve bytes: [`VERSION`]; the
//! session (0: its own, by `setsid`; 1: its own, with fd 0 its controlling
//! tty); the hold of a scope (0: none; 1: two more descriptors, T-122); a
//! byte 0; the count of arguments and the count of variables, each four
//! bytes little-endian. Then each string as four bytes of its length and its
//! bytes: the program, argv\[0\], the working directory, each argument, and
//! each variable's name and value. The descriptors, in order: the socket of
//! the replies, stdin, stdout, stderr, then the hold's two ends.
//!
//! A reply is [`REPLY`] bytes on the socket of the replies: a tag and a
//! number, little-endian.

use std::fmt;

/// The version of the format; a request of another is refused.
pub const VERSION: u8 = 1;
/// The largest request, under the 208 KiB that a socket's buffer holds by
/// default: a command line of a session is far less.
pub const MAX_REQUEST: usize = 160 * 1024;
/// The most arguments of one request.
pub const MAX_ARGS: usize = 4096;
/// The most variables of one request.
pub const MAX_VARS: usize = 4096;
/// The most descriptors of one request: the replies, three standard files
/// and the hold's two ends.
pub const MAX_FDS: usize = 6;
/// The bytes of one reply.
pub const REPLY: usize = 5;
/// The bytes of a request's head.
const HEAD: usize = 12;

/// The session of the program: its own always, so that a signal request
/// reaches its whole group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    /// `setsid`, on pipes.
    Own,
    /// `setsid`, then fd 0 (a pty's slave) its controlling tty.
    Tty,
}

/// One start of a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub session: Session,
    /// Two more descriptors: the child tells its pid on the first and waits
    /// on the second until serve moved it into a scope (T-122).
    pub hold: bool,
    pub program: Vec<u8>,
    pub arg0: Vec<u8>,
    pub cwd: Vec<u8>,
    pub args: Vec<Vec<u8>>,
    pub vars: Vec<(Vec<u8>, Vec<u8>)>,
}

/// Why a request or a reply is refused, in fixed words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused(pub &'static str);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Request {
    /// The descriptors that this request comes with.
    pub fn fds(&self) -> usize {
        if self.hold {
            MAX_FDS
        } else {
            MAX_FDS - 2
        }
    }

    /// The datagram of this request; a request that [`decode`] would
    /// refuse is refused here first.
    pub fn encode(&self) -> Result<Vec<u8>, Refused> {
        self.check()?;
        let session = match self.session {
            Session::Own => 0,
            Session::Tty => 1,
        };
        let mut out = vec![VERSION, session, u8::from(self.hold), 0];
        out.extend_from_slice(&(self.args.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.vars.len() as u32).to_le_bytes());
        let strings = [&self.program, &self.arg0, &self.cwd].into_iter().chain(self.args.iter());
        let vars = self.vars.iter().flat_map(|(k, v)| [k, v]);
        for s in strings.chain(vars) {
            if out.len() + 4 + s.len() > MAX_REQUEST {
                return Err(Refused("the program, its arguments and its environment exceed 160 KiB"));
            }
            out.extend_from_slice(&(s.len() as u32).to_le_bytes());
            out.extend_from_slice(s);
        }
        Ok(out)
    }

    /// The rules of each part, which both ends hold.
    fn check(&self) -> Result<(), Refused> {
        if self.args.len() > MAX_ARGS {
            return Err(Refused("more than 4096 arguments"));
        }
        if self.vars.len() > MAX_VARS {
            return Err(Refused("more than 4096 variables"));
        }
        if self.program.is_empty() {
            return Err(Refused("no program"));
        }
        if self.cwd.is_empty() {
            return Err(Refused("no working directory"));
        }
        let strings = [&self.program, &self.arg0, &self.cwd].into_iter().chain(self.args.iter());
        let vars = self.vars.iter().flat_map(|(k, v)| [k, v]);
        if strings.chain(vars).any(|s| s.contains(&0)) {
            return Err(Refused("a NUL byte, which no program takes"));
        }
        if self.vars.iter().any(|(k, _)| k.is_empty() || k.contains(&b'=')) {
            return Err(Refused("a variable whose name is empty or holds ="));
        }
        Ok(())
    }
}

/// The request in `bytes`, or why it is refused: each length is checked
/// against what is left, and no byte may follow the last string.
pub fn decode(bytes: &[u8]) -> Result<Request, Refused> {
    if bytes.len() > MAX_REQUEST {
        return Err(Refused("a request larger than 160 KiB"));
    }
    if bytes.len() < HEAD {
        return Err(Refused("a request shorter than its head"));
    }
    if bytes[0] != VERSION {
        return Err(Refused("a request of another version"));
    }
    let session = match bytes[1] {
        0 => Session::Own,
        1 => Session::Tty,
        _ => return Err(Refused("an unknown session")),
    };
    let hold = match bytes[2] {
        0 => false,
        1 => true,
        _ => return Err(Refused("an unknown hold")),
    };
    if bytes[3] != 0 {
        return Err(Refused("a reserved byte that is not 0"));
    }
    let count = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
    let (nargs, nvars) = (count(4), count(8));
    if nargs > MAX_ARGS {
        return Err(Refused("more than 4096 arguments"));
    }
    if nvars > MAX_VARS {
        return Err(Refused("more than 4096 variables"));
    }
    let mut rest = &bytes[HEAD..];
    let program = take(&mut rest)?;
    let arg0 = take(&mut rest)?;
    let cwd = take(&mut rest)?;
    // Each string has 4 bytes at least, so a count larger than the request
    // fails at its first missing string, before much is kept.
    let mut args = Vec::with_capacity(nargs.min(64));
    for _ in 0..nargs {
        args.push(take(&mut rest)?);
    }
    let mut vars = Vec::with_capacity(nvars.min(64));
    for _ in 0..nvars {
        let name = take(&mut rest)?;
        vars.push((name, take(&mut rest)?));
    }
    if !rest.is_empty() {
        return Err(Refused("bytes after the last string"));
    }
    let request = Request { session, hold, program, arg0, cwd, args, vars };
    request.check()?;
    Ok(request)
}

/// The next string of `rest`, which then starts after it.
fn take<'a>(rest: &mut &'a [u8]) -> Result<Vec<u8>, Refused> {
    let all: &'a [u8] = rest;
    if all.len() < 4 {
        return Err(Refused("a string whose length is cut"));
    }
    let len = u32::from_le_bytes([all[0], all[1], all[2], all[3]]) as usize;
    let body = &all[4..];
    if len > body.len() {
        return Err(Refused("a string longer than the request"));
    }
    let (string, tail) = body.split_at(len);
    *rest = tail;
    Ok(string.to_vec())
}

/// Whether a request that came with `fds` descriptors, `cut` when the
/// kernel cut its bytes or its descriptors, may run.
pub fn fits(request: &Request, fds: usize, cut: bool) -> Result<(), Refused> {
    if cut {
        return Err(Refused("a request whose bytes or descriptors were cut"));
    }
    if fds != request.fds() {
        return Err(Refused("a request with another count of descriptors"));
    }
    Ok(())
}

/// A reply of the helper on a request's own socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    /// The program runs: its pid. The first reply.
    Started(u32),
    /// The program did not start: the errno of its fork, its directory or
    /// its exec. The only reply.
    Failed(i32),
    /// The request broke a rule of this format. The only reply.
    Refused,
    /// The program ended: its wait status, as `waitpid` gives it. The
    /// second reply.
    Exited(i32),
}

impl Reply {
    pub fn encode(self) -> [u8; REPLY] {
        let (tag, value) = match self {
            Reply::Started(pid) => (b'P', pid as i32),
            Reply::Failed(errno) => (b'E', errno),
            Reply::Refused => (b'N', 0),
            Reply::Exited(status) => (b'X', status),
        };
        let v = value.to_le_bytes();
        [tag, v[0], v[1], v[2], v[3]]
    }

    pub fn decode(bytes: [u8; REPLY]) -> Result<Reply, Refused> {
        let value = i32::from_le_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
        match bytes[0] {
            b'P' if value > 0 => Ok(Reply::Started(value as u32)),
            b'P' => Err(Refused("a pid that is not positive")),
            b'E' => Ok(Reply::Failed(value)),
            b'N' => Ok(Reply::Refused),
            b'X' => Ok(Reply::Exited(value)),
            _ => Err(Refused("an unknown reply")),
        }
    }
}

#[cfg(test)]
#[path = "codec_tests.rs"]
mod tests;
