use std::ffi::c_int;
use std::io::Error;
use std::mem::{MaybeUninit, size_of};
use std::ptr::null_mut;

use anyhow::{Context, Result, bail, ensure};

use super::module::Mac;
use crate::{ProcessInfo, ProcessMemory, ProcessNative, ProcessTimes};

/// Seconds from 1601 to 1970.
const EPOCH: i64 = 11_644_473_600;

impl ProcessNative for Mac {
    fn get_process_info(&self, pid: i64) -> Result<ProcessInfo> {
        let path = process_path(pid)?;
        let pid = i32::try_from(pid)?;
        let size = size_of::<libc::proc_taskallinfo>() as c_int;
        let mut info = MaybeUninit::<libc::proc_taskallinfo>::uninit();
        let found = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTASKALLINFO, 0, info.as_mut_ptr().cast(), size) };
        if found != size {
            return Err(Error::last_os_error())
                .context("Failed to get process info, macOS only allows it for own ones");
        }
        // SAFETY: it's completely filled
        let libc::proc_taskallinfo { pbsd: process, ptinfo: task } = unsafe { info.assume_init() };
        let memory = memory(pid)?;
        Ok(ProcessInfo {
            pid: pid.into(),
            parent_pid: process.pbi_ppid.into(),
            thread_count: task.pti_threadnum.into(),
            path,
            is_elevated: process.pbi_uid == 0,
            memory: ProcessMemory {
                working_set_size: task.pti_resident_size as i64,
                peak_working_set_size: memory.ri_lifetime_max_phys_footprint as i64,
                private_usage: memory.ri_phys_footprint as i64,
                page_file_usage: memory.ri_phys_footprint as i64,
            },
            times: ProcessTimes {
                creation_time: (process.pbi_start_tvsec as i64 + EPOCH) * 10_000_000
                    + process.pbi_start_tvusec as i64 * 10,
                kernel_time: to_time(task.pti_total_system)?,
                user_time: to_time(task.pti_total_user)?,
            },
        })
    }
}

fn memory(pid: c_int) -> Result<libc::rusage_info_v4> {
    let mut usage = MaybeUninit::<libc::rusage_info_v4>::uninit();
    if unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, usage.as_mut_ptr().cast()) } != 0 {
        return Err(Error::last_os_error()).context("Failed to get process memory");
    }
    // SAFETY: it's completely filled
    Ok(unsafe { usage.assume_init() })
}

/// Ticks to 100 nanoseconds. A tick is 1 nanosecond on Intel and about 42 on Apple Silicon.
#[allow(deprecated)]
fn to_time(ticks: u64) -> Result<i64> {
    let mut base = libc::mach_timebase_info { numer: 0, denom: 0 };
    ensure!(unsafe { libc::mach_timebase_info(&raw mut base) } == 0 && base.denom != 0, "Failed to get the clock");
    Ok(i64::try_from(u128::from(ticks) * u128::from(base.numer) / u128::from(base.denom) / 100)?)
}

pub fn process_path(pid: i64) -> Result<String> {
    ensure!(pid > 0, "Invalid pid");
    let mut path = vec![0_u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let length = unsafe { libc::proc_pidpath(i32::try_from(pid)?, path.as_mut_ptr().cast(), path.len() as u32) };
    if length <= 0 {
        return Err(Error::last_os_error()).context("Failed to get process path");
    }
    path.truncate(length as usize);
    Ok(String::from_utf8_lossy(&path).into_owned())
}

pub fn all_pids() -> Result<Vec<i64>> {
    let count = unsafe { libc::proc_listallpids(null_mut(), 0) };
    // some may start in the meantime
    let mut pids = vec![0_i32; usize::try_from(count).unwrap_or_default() + 100];
    let size = (pids.len() * size_of::<i32>()) as c_int;
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), size) };
    let Ok(count @ 1..) = usize::try_from(count) else { bail!("Failed to list processes: {}", Error::last_os_error()) };
    pids.truncate(count);
    Ok(pids.into_iter().filter(|&pid| pid > 0).map(i64::from).collect())
}

/// Without the path.
pub fn short_name(pid: i64) -> Option<String> {
    Some(process_path(pid).ok()?.rsplit('/').next()?.to_owned())
}

/// With its arguments. macOS only tells them for own processes, others just have the path.
pub fn command_line(pid: i64) -> Option<String> {
    arguments(i32::try_from(pid).ok()?).or_else(|| process_path(pid).ok())
}

fn arguments(pid: c_int) -> Option<String> {
    let mut query = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut buffer = vec![0_u8; 1024 * 1024];
    let mut size = buffer.len();
    // SAFETY: the size is the one of the buffer
    let status =
        unsafe { libc::sysctl(query.as_mut_ptr(), 3, buffer.as_mut_ptr().cast(), &raw mut size, null_mut(), 0) };
    (status == 0).then(|| parse_arguments(&buffer[..size])).flatten()
}

/// The number of arguments, the path of the program, some zeros, arguments and environment variables.
fn parse_arguments(buffer: &[u8]) -> Option<String> {
    let (count, rest) = buffer.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let path_end = rest.iter().position(|&byte| byte == 0)?;
    let start = path_end + rest[path_end..].iter().position(|&byte| byte != 0)?;
    let arguments = rest[start..].split(|&byte| byte == 0).take(count);
    Some(arguments.map(String::from_utf8_lossy).collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_arguments() {
        let buffer = [&2_i32.to_ne_bytes()[..], b"/bin/sleep\0\0\0\0sleep\x0031.4\0HOME=/x\0"].concat();
        assert_eq!(parse_arguments(&buffer).unwrap(), "sleep 31.4");
        assert_eq!(parse_arguments(&[1, 0]), None);
    }

    #[test]
    fn cpu_time_has_the_right_unit() {
        let started = std::time::Instant::now();
        let mut usage = MaybeUninit::<libc::rusage>::uninit();
        while started.elapsed().as_millis() < 300 {}
        // SAFETY: it's filled by the call
        let usage = unsafe {
            libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr());
            usage.assume_init()
        };
        let expected = usage.ru_utime.tv_sec * 10_000_000 + i64::from(usage.ru_utime.tv_usec) * 10;
        let info = super::super::module::create().unwrap().get_process_info(std::process::id().into()).unwrap();
        let difference = (info.times.user_time - expected).abs();
        assert!(difference < 1_000_000, "{} instead of {expected}", info.times.user_time);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        assert!((info.times.creation_time / 10_000_000 - EPOCH - now).abs() < 60);
        assert!(info.memory.private_usage > 0 && info.thread_count > 0 && !info.is_elevated);
    }
}
