//! A worker's process, or a worker's and what it started: one that runs a program of its own
//! leads a process group, since the program would outlive a worker killed by its ID alone.

use std::io;
use std::process::{Child, ChildStderr, ExitStatus};

use rustix::io::Errno;
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};

/// A started worker, killed and reaped as one with its group where it leads one. The group is
/// always killed before its leader is reaped: a reaped ID may be someone else's.
pub(super) struct Process {
    child: Child,
    leads_a_group: bool,
    reaped: bool,
}

impl Process {
    /// `child`, which was started in a group of its own if it `leads_a_group`.
    pub fn new(child: Child, leads_a_group: bool) -> Self {
        Self {
            child,
            leads_a_group,
            reaped: false,
        }
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    /// Kills it, and its group if it leads one. Nothing is signalled once it has been reaped.
    pub fn kill(&mut self) -> io::Result<()> {
        self.kill_group();
        self.child.kill()
    }

    /// How it ended, if it has, reaping it.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if !self.may_be_reaped(WaitIdOptions::NOHANG)? {
            return Ok(None);
        }
        let status = self.child.try_wait()?;
        self.reaped |= status.is_some();
        Ok(status)
    }

    /// Waits for it to end, and reaps it.
    pub fn wait(&mut self) -> io::Result<ExitStatus> {
        self.may_be_reaped(WaitIdOptions::empty())?;
        let status = self.child.wait()?;
        self.reaped = true;
        Ok(status)
    }

    /// Whether it may be reaped, or has been. One that leads a group may be once it has ended
    /// and what's left of its group has been killed, here: it can start nothing more then. `how`
    /// says whether to wait for its end.
    fn may_be_reaped(&mut self, how: WaitIdOptions) -> io::Result<bool> {
        if !self.leads_a_group || self.reaped {
            return Ok(true);
        }
        // Looked at, and left to be reaped.
        let options = WaitIdOptions::EXITED
            .union(WaitIdOptions::NOWAIT)
            .union(how);
        let ended = loop {
            match waitid(WaitId::Pid(Pid::from_child(&self.child)), options) {
                Err(Errno::INTR) => {}
                ended => break ended?.is_some(),
            }
        };
        if ended {
            self.kill_group();
        }
        Ok(ended)
    }

    fn kill_group(&self) {
        if self.leads_a_group && !self.reaped {
            // Nothing else to do if it fails, as it does where nobody of the group is left.
            let _ = kill_process_group(Pid::from_child(&self.child), Signal::KILL);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::BufRead as _;
    use std::os::unix::process::CommandExt as _;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use super::*;

    /// A shell in a group of its own that starts a `sleep`, says its ID, and then does `then`.
    fn shell(then: &str) -> (Process, u32) {
        let mut child = Command::new("sh")
            .args(["-c", &format!("sleep 600 & echo $!; {then}")])
            .process_group(0)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut said)
            .unwrap();
        (Process::new(child, true), said.trim().parse().unwrap())
    }

    /// Whether `pid` runs: not gone, nor a zombie nobody has reaped.
    fn runs(pid: u32) -> bool {
        let state = Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        let state = String::from_utf8(state.stdout).unwrap();
        !state.trim().is_empty() && !state.trim().starts_with('Z')
    }

    fn within_a_minute(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(60);
        while !done() {
            assert!(Instant::now() < deadline, "not in 60 s: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn killing_a_group_kills_what_its_leader_started() {
        let (mut leader, started) = shell("wait");
        assert!(runs(started));
        assert_eq!(leader.try_wait().unwrap(), None);
        leader.kill().unwrap();
        assert_eq!(leader.wait().unwrap().code(), None);
        within_a_minute("the leader's program killed", || !runs(started));
        // Reaped: asked again, it answers the same.
        assert!(leader.try_wait().unwrap().is_some());
        leader.kill().unwrap();
    }

    #[test]
    fn the_group_of_a_reaped_leader_is_never_signalled() {
        // A group that still runs stands in for the stranger's that a reaped ID may name.
        let (mut leader, started) = shell("wait");
        leader.reaped = true;
        leader.kill_group();
        // Time for a wrong signal to land: one that hasn't yet passes, and no right version
        // fails.
        std::thread::sleep(Duration::from_millis(200));
        assert!(runs(leader.id()) && runs(started));
        leader.reaped = false;
        leader.kill().unwrap();
        leader.wait().unwrap();
        within_a_minute("the group killed", || !runs(started));
    }

    #[test]
    fn a_leader_that_ends_by_itself_leaves_nothing_running() {
        // However its end is found: asked for, or waited for.
        let (mut asked, started) = shell("exit 3");
        let mut status = None;
        within_a_minute("the leader ended", || {
            status = asked.try_wait().unwrap();
            status.is_some()
        });
        assert_eq!(status.and_then(|status| status.code()), Some(3));
        // Known to be reaped, so nothing more is signalled or waited for.
        assert!(asked.try_wait().unwrap().is_some());
        within_a_minute("what it started killed", || !runs(started));

        let (mut waited, started) = shell("exit 4");
        assert_eq!(waited.wait().unwrap().code(), Some(4));
        within_a_minute("what it started killed", || !runs(started));
    }
}
