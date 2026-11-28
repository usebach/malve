//! Whose pipe is it? Another account on the computer could create a pipe
//! under our name first and pose as Malve, so both ends are tied to the
//! user's security identifier.

use std::ffi::c_void;
use std::fs::File;
use std::os::windows::io::AsRawHandle;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetSecurityInfo, SE_KERNEL_OBJECT,
};
use windows::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{PWSTR, Result};

fn free(pointer: *mut c_void) {
    unsafe { LocalFree(Some(HLOCAL(pointer))) };
}

/// A security identifier in its `S-1-5-…` form.
fn text(sid: PSID) -> Result<String> {
    let mut wide = PWSTR::null();
    unsafe { ConvertSidToStringSidW(sid, &mut wide)? };
    let text = unsafe { wide.to_string() }.unwrap_or_default();
    free(wide.0.cast());
    Ok(text)
}

/// The identifier of the account this program runs as.
pub(super) fn current_user() -> Result<String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)? };
    // Words, so the structure read from it is aligned.
    let mut buffer = [0u64; 32];
    let mut length = 0;
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut length,
        )
    };
    let _ = unsafe { CloseHandle(token) };
    read?;
    // SAFETY: a successful call wrote a TOKEN_USER at the start.
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    text(user.User.Sid)
}

/// The identifier of whoever owns the other end of an open pipe.
fn owner(pipe: &File) -> Result<String> {
    let mut sid = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    unsafe {
        GetSecurityInfo(
            HANDLE(pipe.as_raw_handle()),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut sid),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
        .ok()?;
    }
    // `sid` points into the descriptor, so read it before freeing.
    let result = text(sid);
    free(descriptor.0);
    result
}

/// True if the pipe was made by this user. Only an account with restore
/// rights could give a pipe someone else's name as owner.
pub(super) fn is_ours(pipe: &File) -> bool {
    matches!((owner(pipe), current_user()), (Ok(a), Ok(b)) if a == b && !a.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_current_user() {
        assert!(current_user().unwrap().starts_with("S-1-"));
    }
}
