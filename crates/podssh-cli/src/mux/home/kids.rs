//! The processes that the guard started, and how each ended. On Unix the
//! guard reaps each child it has, also one that it had before it became a
//! newer program in the same process, so none stays as a zombie.

use super::spawn::Kid;

#[derive(Default)]
pub struct Kids {
    #[cfg(not(unix))]
    children: Vec<Kid>,
    #[cfg(unix)]
    alive: Vec<u32>,
}

impl Kids {
    pub fn add(&mut self, child: Kid) -> u32 {
        let pid = child.id();
        #[cfg(unix)]
        self.alive.push(pid);
        #[cfg(not(unix))]
        self.children.push(child);
        pid
    }

    /// Each child that ended since the last call: its number and how.
    #[cfg(unix)]
    pub fn reap(&mut self) -> Vec<(u32, String)> {
        let mut ended = Vec::new();
        loop {
            let mut status = 0;
            // SAFETY: a wait that does not block, for any child.
            let pid = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
            let Ok(pid) = u32::try_from(pid) else { break };
            if pid == 0 {
                break;
            }
            let how = if libc::WIFSIGNALED(status) {
                format!("signal {}", libc::WTERMSIG(status))
            } else {
                format!("exit code {}", libc::WEXITSTATUS(status))
            };
            self.alive.retain(|p| *p != pid);
            ended.push((pid, how));
        }
        ended
    }

    #[cfg(not(unix))]
    pub fn reap(&mut self) -> Vec<(u32, String)> {
        let mut ended = Vec::new();
        self.children.retain_mut(|child| match child.try_wait() {
            Ok(None) => true,
            Ok(Some(status)) => {
                ended.push((child.id(), status.to_string()));
                false
            }
            Err(e) => {
                ended.push((child.id(), super::place::said(&e)));
                false
            }
        });
        ended
    }

    #[cfg(unix)]
    pub fn has(&self, pid: u32) -> bool {
        self.alive.contains(&pid)
    }

    #[cfg(not(unix))]
    pub fn has(&self, pid: u32) -> bool {
        self.children.iter().any(|child| child.id() == pid)
    }

    /// End a child for good. Its number is no stranger's, as it was not
    /// reaped yet.
    #[cfg(unix)]
    pub fn kill(&mut self, pid: u32) {
        if let (true, Ok(number)) = (self.has(pid), i32::try_from(pid)) {
            // SAFETY: a signal to a child of this process.
            unsafe { libc::kill(number, libc::SIGKILL) };
        }
    }

    #[cfg(not(unix))]
    pub fn kill(&mut self, pid: u32) {
        for child in self.children.iter_mut().filter(|child| child.id() == pid) {
            let _ = child.kill();
        }
    }
}
