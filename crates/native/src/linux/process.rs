#![allow(unsafe_code)]

use std::fs::{read, read_dir, read_link, read_to_string};
use std::io::{Error, ErrorKind};
use std::os::unix::process::CommandExt;
use std::process::Command;

use anyhow::{Context, Result, ensure};
use regex::Regex;

use super::module::Linux;
use crate::{ProcessInfo, ProcessMemory, ProcessNative, ProcessTimes};

impl ProcessNative for Linux {
    fn get_process_info(&self, pid: i64) -> Result<ProcessInfo> {
        let path = process_path(pid)?;
        let stat = read_to_string(format!("/proc/{pid}/stat")).context("Failed to open process stat file")?;
        let status = read_to_string(format!("/proc/{pid}/status")).context("Failed to open process status file")?;
        let ticks_per_second = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        let mut info = parse_info(&stat, &status, ticks_per_second).context("Unknown format of the process info")?;
        info.pid = pid;
        info.path = path;
        Ok(info)
    }
}

/// The process keeps running without this app and its terminal.
pub fn detach(command: &mut Command) {
    // SAFETY: only `setsid` runs between fork and exec, that's allowed there
    unsafe {
        command.pre_exec(|| if libc::setsid() == -1 { Err(Error::last_os_error()) } else { Ok(()) });
    }
}

/// `name` is a regular expression for the whole command line, like in `pgrep -f`. Sorted by id.
pub fn find_pid_by_name(name: &str) -> Result<Vec<i64>> {
    find(name, |pid| {
        let command = read(format!("/proc/{pid}/cmdline")).ok()?;
        let command = String::from_utf8_lossy(&command).trim_end_matches('\0').replace('\0', " ");
        // kernel threads don't have one
        if command.is_empty() { short_name(pid) } else { Some(command) }
    })
}

/// `name` is a regular expression for the name without the path, like in `pkill`. Linux only keeps its first 15
/// characters. Returns how many were killed.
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

pub fn process_path(pid: i64) -> Result<String> {
    ensure!(pid > 0, "Invalid pid");
    let path = read_link(format!("/proc/{pid}/exe")).context("Failed to get process path")?;
    Ok(path.to_string_lossy().into_owned())
}

fn short_name(pid: i64) -> Option<String> {
    Some(read_to_string(format!("/proc/{pid}/comm")).ok()?.trim_end().to_owned())
}

fn find(pattern: &str, text: impl Fn(i64) -> Option<String>) -> Result<Vec<i64>> {
    let pattern = Regex::new(pattern)?;
    let mut pids = Vec::new();
    for entry in read_dir("/proc")? {
        let entry = match entry {
            Ok(entry) => entry,
            // it has just finished
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        if let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<i64>().ok())
            && text(pid).is_some_and(|text| pattern.is_match(&text))
        {
            pids.push(pid);
        }
    }
    pids.sort_unstable();
    Ok(pids)
}

/// Everything except `pid` and `path`.
fn parse_info(stat: &str, status: &str, ticks_per_second: i64) -> Option<ProcessInfo> {
    // the second field is the name in brackets, it can contain spaces and brackets
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    // numbers as in `man proc_pid_stat`
    let field = |number: usize| fields.get(number - 3)?.parse::<i64>().ok();
    let time = |number: usize| Some(field(number)? * 10_000_000 / ticks_per_second);
    let line = |name: &str| status.lines().find_map(|line| line.strip_prefix(name))?.split_whitespace().next();
    // kernel threads don't have it
    let memory = line("VmRSS:").and_then(|kilobytes| kilobytes.parse::<i64>().ok()).unwrap_or(0) * 1024;
    let effective_user = status.lines().find_map(|line| line.strip_prefix("Uid:"))?.split_whitespace().nth(1)?;
    Some(ProcessInfo {
        pid: 0,
        parent_pid: field(4)?,
        thread_count: line("Threads:")?.parse().ok()?,
        path: String::new(),
        is_elevated: effective_user == "0",
        memory: ProcessMemory {
            working_set_size: memory,
            peak_working_set_size: memory,
            private_usage: memory,
            page_file_usage: memory,
        },
        times: ProcessTimes { creation_time: 0, kernel_time: time(15)?, user_time: time(14)? },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_process_info() {
        let stat = "1234 (Web (Content) x) S 77 1 1 0 -1 4194560 9 0 0 0 250 50 0 0 20 0 12 0 9 9 9";
        let status = "Name:\tx\nUid:\t1000\t0\t0\t0\nVmRSS:\t    2048 kB\nThreads:\t12\n";
        let info = parse_info(stat, status, 100).unwrap();
        assert_eq!((info.parent_pid, info.thread_count, info.is_elevated), (77, 12, true));
        assert_eq!((info.times.user_time, info.times.kernel_time), (25_000_000, 5_000_000));
        assert_eq!(info.memory.working_set_size, 2048 * 1024);
    }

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
