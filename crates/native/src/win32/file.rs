use std::path::Path;

use anyhow::{Context, Result};
use windows::Win32::Foundation::{HANDLE, LUID};
use windows::Win32::Security::Authorization::{SE_FILE_OBJECT, SetNamedSecurityInfoW};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupAccountNameW, LookupPrivilegeValueW, OWNER_SECURITY_INFORMATION,
    PSID, SE_PRIVILEGE_ENABLED, SE_RESTORE_NAME, SID_NAME_USE, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use super::Handle;
use crate::Unsupported;

/// Windows has lists of users instead of numbers like 755. New files get the list of their folder.
pub fn set_file_mode(_: &Path, _: u32) -> Result<()> {
    Err(Unsupported("setFileMode").into())
}

/// `user` is a name like `bob` or `PC\bob`.
pub fn set_file_owner(path: &Path, user: &str) -> Result<()> {
    // the longest SID has 68 bytes
    let mut sid = [0_u32; 32];
    let (mut sid_size, mut domain_size) = (size_of_val(&sid) as u32, 256);
    let mut domain = [0_u16; 256];
    let sid_pointer = PSID(sid.as_mut_ptr().cast());
    let domain_pointer = Some(PWSTR(domain.as_mut_ptr()));
    let mut kind = SID_NAME_USE::default();
    let name = HSTRING::from(user);
    unsafe {
        LookupAccountNameW(
            PCWSTR::null(),
            &name,
            Some(sid_pointer),
            &mut sid_size,
            domain_pointer,
            &mut domain_size,
            &mut kind,
        )
        .with_context(|| format!("There is no user {user}"))?;
        // Administrators have this right, but it's turned off by default
        let _ = allow_other_owners();
        let path = HSTRING::from(path.as_os_str());
        SetNamedSecurityInfoW(&path, SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, Some(sid_pointer), None, None, None)
            .ok()
            .with_context(|| format!("Can't give the file to {user}"))
    }
}

fn allow_other_owners() -> Result<()> {
    let mut token = HANDLE::default();
    let mut id = LUID::default();
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token)?;
        let token = Handle(token);
        LookupPrivilegeValueW(PCWSTR::null(), SE_RESTORE_NAME, &mut id)?;
        let privileges = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES { Luid: id, Attributes: SE_PRIVILEGE_ENABLED }],
        };
        Ok(AdjustTokenPrivileges(token.0, false, Some(&privileges), 0, None, None)?)
    }
}
