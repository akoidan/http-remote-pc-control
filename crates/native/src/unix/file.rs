#![allow(unsafe_code)]

use std::ffi::CString;
use std::fs::{Permissions, set_permissions};
use std::io::Error;
use std::os::unix::fs::{PermissionsExt, chown};
use std::path::Path;

use anyhow::{Context, Result, ensure};

/// Like `chmod`, `mode` is e.g. `0o755`.
pub fn set_file_mode(path: &Path, mode: u32) -> Result<()> {
    set_permissions(path, Permissions::from_mode(mode)).with_context(|| format!("Can't set permissions {mode:o}"))
}

/// Like `chown user:` with the main group of the user. Only root can give files to others.
pub fn set_file_owner(path: &Path, user: &str) -> Result<()> {
    let (uid, gid) = find_user(user)?;
    chown(path, Some(uid), Some(gid)).with_context(|| format!("Can't give the file to {user}, only root can do it"))
}

fn find_user(name: &str) -> Result<(u32, u32)> {
    let c_name = CString::new(name)?;
    let mut buffer = vec![0; 64 * 1024];
    let mut found = std::ptr::null_mut();
    // SAFETY: all pointers are valid during the call, and the result points into `user` and `buffer`
    unsafe {
        let mut user: libc::passwd = std::mem::zeroed();
        let code = libc::getpwnam_r(c_name.as_ptr(), &mut user, buffer.as_mut_ptr(), buffer.len(), &mut found);
        ensure!(code == 0, "Can't look up the user {name}: {}", Error::from_raw_os_error(code));
        ensure!(!found.is_null(), "There is no user {name}");
        Ok((user.pw_uid, user.pw_gid))
    }
}
