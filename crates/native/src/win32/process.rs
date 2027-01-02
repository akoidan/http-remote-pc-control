use std::os::windows::process::CommandExt;
use std::process::Command;

use anyhow::{Context, Result, anyhow};
use windows::Win32::Foundation::{ERROR_INVALID_PARAMETER, FILETIME};
use windows::Win32::Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW, DETACHED_PROCESS, GetProcessTimes, OpenProcess, PROCESS_ACCESS_RIGHTS,
    PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION, PROCESS_TERMINATE, PROCESS_VM_READ, QueryFullProcessImageNameW,
    TerminateProcess,
};
use windows::core::PWSTR;

use super::module::Win32;
use super::startup::is_elevated;
use super::{Handle, failed};
use crate::{ProcessInfo, ProcessMemory, ProcessNative, ProcessTimes};

impl ProcessNative for Win32 {
    fn get_process_info(&self, pid: i64) -> Result<ProcessInfo> {
        let process = open_process(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
        let entry = processes()?.into_iter().find(|entry| i64::from(entry.pid) == pid);
        let entry = entry.context("Process not found in snapshot")?;
        Ok(ProcessInfo {
            pid,
            parent_pid: entry.parent_pid.into(),
            thread_count: entry.thread_count.into(),
            path: process_path(&process)?,
            is_elevated: is_elevated(process.0)?,
            memory: memory(&process)?,
            times: times(&process)?,
        })
    }
}

/// The process keeps running without this app and its console.
pub fn detach(command: &mut Command) {
    command.creation_flags(DETACHED_PROCESS.0 | CREATE_NEW_PROCESS_GROUP.0);
}

/// For a program whose output is read. It gets a console that nobody sees, some programs need one.
pub fn hide_console(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW.0 | CREATE_NEW_PROCESS_GROUP.0);
}

/// Most console programs write in the old encoding of the system, newer ones in UTF-8.
pub fn program_text(bytes: &[u8]) -> String {
    if let Ok(text) = str::from_utf8(bytes) {
        return text.to_owned();
    }
    let no_flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let length = unsafe { MultiByteToWideChar(CP_OEMCP, no_flags, bytes, None) };
    let mut text = vec![0; length.max(0) as usize];
    unsafe { MultiByteToWideChar(CP_OEMCP, no_flags, bytes, Some(&mut text)) };
    String::from_utf16_lossy(&text)
}

/// Any part of the name without `.exe`. The order is the same as in PowerShell: by name, then by id. hotkey-hub configs
/// tell windows apart by it.
pub fn find_pid_by_name(name: &str) -> Result<Vec<i64>> {
    let name = name.to_lowercase();
    let mut found: Vec<_> = processes()?
        .into_iter()
        .map(|entry| (entry.name.to_lowercase(), entry.pid))
        .map(|(name, pid)| (name.strip_suffix(".exe").map(str::to_owned).unwrap_or(name), pid))
        .filter(|(found, _)| found.contains(&name))
        .collect();
    found.sort();
    Ok(found.into_iter().map(|(_, pid)| pid.into()).collect())
}

/// The whole name with `.exe`. Returns how many were killed.
pub fn kill_by_name(name: &str) -> Result<usize> {
    let mut killed = 0;
    let mut error = None;
    for entry in processes()?.into_iter().filter(|entry| entry.name.eq_ignore_ascii_case(name)) {
        match kill_by_pid(entry.pid.into()) {
            Ok(count) => killed += count,
            Err(e) => error = Some(e),
        }
    }
    error.map_or(Ok(killed), Err)
}

/// 0 if there's no such process.
pub fn kill_by_pid(pid: i64) -> Result<usize> {
    let Ok(pid) = u32::try_from(pid) else { return Ok(0) };
    let process = match unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) } {
        Ok(process) => Handle(process),
        Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => return Ok(0),
        Err(e) => return Err(failed("OpenProcess")(e)),
    };
    unsafe { TerminateProcess(process.0, 1) }.map_err(failed("TerminateProcess"))?;
    Ok(1)
}

pub fn open_process(pid: i64, access: PROCESS_ACCESS_RIGHTS) -> Result<Handle> {
    let pid = u32::try_from(pid).map_err(|_| anyhow!("Wrong process id {pid}"))?;
    let process = unsafe { OpenProcess(access, false, pid) }.map_err(failed("OpenProcess"))?;
    Ok(Handle(process))
}

pub fn process_path(process: &Handle) -> Result<String> {
    let mut path = [0; 1024];
    let mut length = path.len() as u32;
    unsafe { QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length) }
        .map_err(failed("QueryFullProcessImageNameW"))?;
    Ok(String::from_utf16_lossy(&path[..length as usize]))
}

fn memory(process: &Handle) -> Result<ProcessMemory> {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of_val(&counters) as u32;
    let pointer = (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>();
    unsafe { GetProcessMemoryInfo(process.0, pointer, size) }.map_err(failed("GetProcessMemoryInfo"))?;
    Ok(ProcessMemory {
        working_set_size: counters.WorkingSetSize as i64,
        peak_working_set_size: counters.PeakWorkingSetSize as i64,
        private_usage: counters.PrivateUsage as i64,
        page_file_usage: counters.PagefileUsage as i64,
    })
}

fn times(process: &Handle) -> Result<ProcessTimes> {
    let [mut creation, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    unsafe { GetProcessTimes(process.0, &mut creation, &mut exit, &mut kernel, &mut user) }
        .map_err(failed("GetProcessTimes"))?;
    let number = |time: FILETIME| (i64::from(time.dwHighDateTime) << 32) | i64::from(time.dwLowDateTime);
    Ok(ProcessTimes { creation_time: number(creation), kernel_time: number(kernel), user_time: number(user) })
}

struct Entry {
    pid: u32,
    parent_pid: u32,
    thread_count: u32,
    name: String,
}

fn processes() -> Result<Vec<Entry>> {
    let snapshot =
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map_err(failed("CreateToolhelp32Snapshot"))?;
    let snapshot = Handle(snapshot);
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut entries = Vec::new();
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    more.clone().map_err(failed("Process32FirstW"))?;
    while more.is_ok() {
        let length = entry.szExeFile.iter().position(|&unit| unit == 0).unwrap_or(entry.szExeFile.len());
        // PowerShell's name for it, Windows has "[System Process]"
        let idle = entry.th32ProcessID == 0;
        entries.push(Entry {
            pid: entry.th32ProcessID,
            parent_pid: entry.th32ParentProcessID,
            thread_count: entry.cntThreads,
            name: if idle { "Idle".to_owned() } else { String::from_utf16_lossy(&entry.szExeFile[..length]) },
        });
        more = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    Ok(entries)
}
