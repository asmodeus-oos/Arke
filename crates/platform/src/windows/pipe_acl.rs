//! Security for Arke's own named pipes (#1278): who may connect, and who did.
//!
//! A named pipe made without a descriptor gets the creating process's default DACL. For the
//! resident Arke's pipe that serves the integration API (the open folders, the selection,
//! whole-computer search) that is a property of the token rather than a decision. This module
//! states it: the signed-in user and SYSTEM, no inherited entries. The server also checks each
//! client's SID, so a pipe reached from another account is refused even if the descriptor is ever
//! widened.

use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::System::Pipes::GetNamedPipeClientProcessId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::{Owned, PCWSTR, PWSTR};

/// Whether `s` is a plain SID string (`S-1-5-21-...`): digits and dashes only, so nothing but a
/// SID can be written into the descriptor below.
fn is_plain_sid(s: &str) -> bool {
    s.strip_prefix("S-1-").is_some_and(|rest| {
        !rest.is_empty()
            && s.len() <= 184
            && rest
                .split('-')
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// The descriptor's SDDL: full access for SYSTEM and `sid`, protected from inherited entries.
fn sddl(sid: &str) -> Option<String> {
    is_plain_sid(sid).then(|| format!("D:P(A;;GA;;;SY)(A;;GA;;;{sid})"))
}

/// A pipe's security descriptor with the attributes `CreateNamedPipeW` takes, freed on drop.
pub struct PipeAcl {
    descriptor: PSECURITY_DESCRIPTOR,
    attributes: SECURITY_ATTRIBUTES,
}

// SAFETY: after construction the attributes point at the descriptor and nothing writes to either;
// Win32 reads them during `CreateNamedPipeW`. The descriptor is freed once, in `Drop`.
unsafe impl Send for PipeAcl {}
// SAFETY: as above.
unsafe impl Sync for PipeAcl {}

impl PipeAcl {
    /// The descriptor of this account and SYSTEM. `None` when the account's SID can't be read; the
    /// pipe then keeps the default DACL, as before.
    pub fn for_current_user() -> Option<Self> {
        let sid = current_user_sid()?;
        let wide = arke_core::wide(&sddl(&sid)?);
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: wide is NUL-terminated and valid for the call; descriptor is freed in `Drop`.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(wide.as_ptr()),
                SDDL_REVISION_1,
                &raw mut descriptor,
                None,
            )
        }
        .ok()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        Some(Self {
            descriptor,
            attributes,
        })
    }

    /// What to pass to `CreateNamedPipeW` as its security attributes.
    pub fn attributes(&self) -> *const SECURITY_ATTRIBUTES {
        &raw const self.attributes
    }
}

impl Drop for PipeAcl {
    fn drop(&mut self) {
        // Ignored: nothing to do if freeing fails.
        // SAFETY: the descriptor was allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
        let _ = unsafe { LocalFree(Some(HLOCAL(self.descriptor.0))) };
    }
}

/// Whether the client on `pipe` is the account this process runs as. A process whose own SID can't
/// be read accepts the client: the descriptor is the barrier, and this only adds to it.
pub fn pipe_client_is_current_user(pipe: HANDLE) -> bool {
    let Some(ours) = current_user_sid() else {
        return true;
    };
    client_user_sid(pipe).is_some_and(|theirs| theirs == ours)
}

/// The SID of the account that owns the process on the other end of the connected `pipe`. Reading
/// another account's token is refused by Windows, which is the answer wanted here.
fn client_user_sid(pipe: HANDLE) -> Option<String> {
    let mut pid = 0u32;
    // SAFETY: pipe is a connected pipe handle; pid is a valid out pointer.
    unsafe { GetNamedPipeClientProcessId(pipe, &raw mut pid) }.ok()?;
    // SAFETY: plain call; the handle is closed on drop.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    // SAFETY: OpenProcess returned a new handle that only this function holds.
    let process = unsafe { Owned::new(process) };
    let mut token = HANDLE::default();
    // SAFETY: process is a valid handle; token is a valid out pointer.
    unsafe { OpenProcessToken(*process, TOKEN_QUERY, &raw mut token) }.ok()?;
    // SAFETY: OpenProcessToken returned a new handle that only this function holds.
    let token = unsafe { Owned::new(token) };
    token_user_sid(*token)
}

/// The token's user SID as a string.
fn token_user_sid(token: HANDLE) -> Option<String> {
    let mut len = 0u32;
    // Ignored: without a buffer the call only reports the size needed, and `len` is checked below.
    // SAFETY: the first call only asks for the required size.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &raw mut len) };
    if len == 0 || len > 64 * 1024 {
        return None;
    }
    // u64 alignment so TOKEN_USER can be read in place.
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: buf holds at least len bytes, is suitably aligned and valid for the call.
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            len,
            &raw mut len,
        )
    }
    .ok()?;
    // SAFETY: on success buf starts with a TOKEN_USER whose pointers point into buf.
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    // SAFETY: user.User.Sid is a valid SID; text is a valid out pointer.
    unsafe { ConvertSidToStringSidW(user.User.Sid, &raw mut text) }.ok()?;
    // SAFETY: the call allocated the string for this function; LocalFree'd on drop, after it is
    // copied below.
    let memory = unsafe { Owned::new(HLOCAL(text.0.cast())) };
    // SAFETY: text is a system-allocated NUL-terminated string.
    let sid = unsafe { text.to_string() }.ok();
    drop(memory);
    sid.filter(|s| is_plain_sid(s))
}

/// This process's user SID as a string.
fn current_user_sid() -> Option<String> {
    let mut token = HANDLE::default();
    // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing; token is a valid
    // out pointer.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: token is a valid out pointer.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) }.ok()?;
    // SAFETY: OpenProcessToken returned a new handle that only this function holds.
    let token = unsafe { Owned::new(token) };
    token_user_sid(*token)
}

#[cfg(test)]
mod tests {
    use super::{is_plain_sid, sddl};

    #[test]
    fn the_descriptor_names_only_system_and_the_account() {
        let sid = "S-1-5-21-1004336348-1177238915-682003330-1001";
        assert_eq!(
            sddl(sid).unwrap_or_default(),
            format!("D:P(A;;GA;;;SY)(A;;GA;;;{sid})")
        );
        assert!(sddl("S-1-5-18").is_some());
        // Anything that isn't a plain SID could rewrite the descriptor, so it is refused.
        for bad in [
            "",
            "S-1-",
            "S-1-5-21)(A;;GA;;;WD",
            "everyone",
            "S-2-5-18",
            "S-1-5-a",
        ] {
            assert!(!is_plain_sid(bad), "{bad}");
            assert!(sddl(bad).is_none(), "{bad}");
        }
    }
}
