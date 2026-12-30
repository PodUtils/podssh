//! A session of `cat` over any road that stays open, for the tests of what
//! ends one (T-1319).

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

/// How long after a change a session may still be open: a look, and a list
/// with no signature that must stand first; the rest is for a slow machine.
const SOON: Duration = Duration::from_secs(40);

/// A session of `cat` that stays open.
pub struct Open {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Open {
    pub fn new(cmd: &mut Command) -> Open {
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let (input, output) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let mut open = Open { child, input, output: BufReader::new(output) };
        assert!(open.echoes(), "the session is not open: {}", open.said());
        open
    }

    /// Whether a line comes back.
    pub fn echoes(&mut self) -> bool {
        let mut line = String::new();
        self.input.write_all(b"still here\n").and_then(|()| self.input.flush()).is_ok()
            && self.output.read_line(&mut line).is_ok()
            && line == "still here\n"
    }

    /// Its exit code and its words, once it ended by itself.
    pub fn ended(&mut self) -> (i32, String) {
        let start = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return (status.code().unwrap_or(-1), self.said());
            }
            assert!(start.elapsed() < SOON, "the session is still open");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn said(&mut self) -> String {
        let _ = self.child.kill();
        let mut said = String::new();
        if let Some(mut err) = self.child.stderr.take() {
            let _ = std::io::Read::read_to_string(&mut err, &mut said);
        }
        said
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
