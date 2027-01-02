#![allow(unsafe_code)]

use std::io::Error;
use std::os::unix::process::CommandExt;
use std::process::Command;

use anyhow::{Context, Result};
use regex::Regex;

use crate::os::process::{all_pids, command_line, short_name};

/// The process keeps running without this app and its terminal.
pub fn detach(command: &mut Command) {
    // SAFETY: only `setsid` runs between fork and exec, that's allowed there
    unsafe {
        command.pre_exec(|| if libc::setsid() == -1 { Err(Error::last_os_error()) } else { Ok(()) });
    }
}

/// For a program whose output is read. There are no consoles to hide.
pub fn hide_console(command: &mut Command) {
    detach(command);
}

pub fn program_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// `name` is a regular expression for the whole command line, like in `pgrep -f`. Sorted by id.
pub fn find_pid_by_name(name: &str) -> Result<Vec<i64>> {
    find(name, command_line)
}

/// `name` is a regular expression for the name without the path, like in `pkill`. Returns how many
/// were killed.
pub fn kill_by_name(name: &str) -> Result<usize> {
    let mut killed = 0;
    let mut error = None;
    for pid in find(name, short_name)? {
        match kill_by_pid(pid) {
            Ok(count) => killed += count,
            Err(e) => error = Some(e),
        }
    }
    error.map_or(Ok(killed), Err)
}

/// 0 if there's no such process.
pub fn kill_by_pid(pid: i64) -> Result<usize> {
    // 0 and negative numbers mean groups of processes, -1 is all of them
    let Some(pid) = i32::try_from(pid).ok().filter(|&pid| pid > 0) else { return Ok(0) };
    if unsafe { libc::kill(pid, libc::SIGKILL) } == 0 {
        return Ok(1);
    }
    let error = Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        return Ok(0);
    }
    Err(error).with_context(|| format!("Failed to kill {pid}"))
}

fn find(pattern: &str, text: impl Fn(i64) -> Option<String>) -> Result<Vec<i64>> {
    let pattern = Regex::new(pattern)?;
    let mut pids = all_pids()?;
    pids.retain(|&pid| text(pid).is_some_and(|text| pattern.is_match(&text)));
    pids.sort_unstable();
    Ok(pids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_kills_processes() {
        let start = || Command::new("sleep").arg("31.4159").spawn().unwrap();
        let mut children = [start(), start()];
        let mut ids = children.each_ref().map(|child| i64::from(child.id()));
        ids.sort_unstable();
        // the child may still be a copy of this test for a moment
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(find_pid_by_name("^sleep 31.4159$").unwrap(), ids);
        assert_eq!(find_pid_by_name("no such program 27182").unwrap(), [0; 0]);
        assert_eq!(ids.map(|pid| kill_by_pid(pid).unwrap()), [1, 1]);
        for child in &mut children {
            assert!(!child.wait().unwrap().success());
        }
        assert_eq!(kill_by_pid(ids[0]).unwrap(), 0);
        assert_eq!([0, -1].map(|pid| kill_by_pid(pid).unwrap()), [0, 0]);
    }
}
