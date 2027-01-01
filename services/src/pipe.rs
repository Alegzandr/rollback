//! Who may open the pipe of the interface: the programs of this Windows user, and nobody else.
//!
//! By default, Windows lets every user of the PC read from a pipe, and the sandboxed programs of this one.

use std::{ffi::c_void, io, os::windows::io::AsRawHandle, ptr};

use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, DuplicateHandle, HANDLE, LocalFree},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
            },
            GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        System::{
            Pipes::GetNamedPipeClientProcessId,
            Threading::{
                GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_DUP_HANDLE, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
    },
    core::PWSTR,
};

pub struct Access(PSECURITY_DESCRIPTOR);

impl Access {
    pub fn current_user() -> io::Result<Self> {
        // Full access for this user, inherited from nowhere. Programs under the ordinary level of trust,
        // such as the pages of a browser, can neither write nor read.
        let text = format!("D:P(A;;GA;;;{})S:(ML;;NWNR;;;ME)", current_user()?);
        let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let mut descriptor = ptr::null_mut();
        // SAFETY: the text ends with a zero, and the result is freed once, when dropped.
        check(unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        })?;
        Ok(Self(descriptor))
    }

    /// `first`: fails when the name is already taken.
    pub fn create(&self, name: &str, first: bool) -> io::Result<NamedPipeServer> {
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        };
        let attributes: *mut c_void = (&raw mut attributes).cast();
        // SAFETY: the structure is local, and the descriptor lives as long as `self`.
        unsafe { ServerOptions::new().first_pipe_instance(first).create_with_security_attributes_raw(name, attributes) }
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        // SAFETY: given by Windows, and freed once.
        unsafe { LocalFree(self.0) };
    }
}

/// Windows forgets how a process ended once nobody holds it. The interface gets a hold on this one, which
/// only allows such questions: `Rollback.exe --ended-by-hand` then asks it.
pub fn let_client_see_the_end(client: &NamedPipeServer) -> io::Result<()> {
    let mut process = 0;
    let mut hold = ptr::null_mut();
    // SAFETY: the pipe is open and the results are local. The handle of the client is closed once. The new
    // one belongs to the client, and goes with it.
    unsafe {
        check(GetNamedPipeClientProcessId(client.as_raw_handle(), &mut process))?;
        let client = OpenProcess(PROCESS_DUP_HANDLE, 0, process);
        if client.is_null() {
            return Err(io::Error::last_os_error());
        }
        let this = GetCurrentProcess();
        let given = check(DuplicateHandle(this, this, client, &mut hold, PROCESS_QUERY_LIMITED_INFORMATION, 0, 0));
        CloseHandle(client);
        given
    }
}

fn check(result: i32) -> io::Result<()> {
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// The identifier of the user who runs this program, such as `S-1-5-21-...`.
fn current_user() -> io::Result<String> {
    // Aligned for the structure, and longer than the longest identifier behind it.
    let mut user = [0u64; 32];
    let mut token: HANDLE = ptr::null_mut();
    let mut length = 0;
    let mut text: PWSTR = ptr::null_mut();
    // SAFETY: the buffer is local and passed with its size. Windows points to an identifier inside it,
    // which is read before it goes. The handle and the text are freed once.
    unsafe {
        check(OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token))?;
        let size = size_of_val(&user) as u32;
        let read = check(GetTokenInformation(token, TokenUser, user.as_mut_ptr().cast(), size, &mut length));
        CloseHandle(token);
        read?;
        check(ConvertSidToStringSidW((*user.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut text))?;
        let end = (0..).take_while(|&at| *text.add(at) != 0).count();
        let copy = String::from_utf16_lossy(std::slice::from_raw_parts(text, end));
        LocalFree(text.cast());
        Ok(copy)
    }
}

#[cfg(test)]
mod tests {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::windows::named_pipe::ClientOptions,
    };
    use windows_sys::Win32::Security::{
        Authorization::{ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SE_KERNEL_OBJECT},
        DACL_SECURITY_INFORMATION, LABEL_SECURITY_INFORMATION,
    };

    use super::*;

    /// What Windows applies to this pipe.
    fn rules(pipe: &NamedPipeServer) -> String {
        let what = DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION;
        let (mut descriptor, mut text) = (ptr::null_mut(), ptr::null_mut());
        // SAFETY: the handle is open, and the results are local. They are left to the end of the test.
        unsafe {
            let handle = pipe.as_raw_handle();
            let error = GetSecurityInfo(
                handle,
                SE_KERNEL_OBJECT,
                what,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut descriptor,
            );
            assert_eq!(error, 0);
            let revision = SDDL_REVISION_1;
            check(ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor,
                revision,
                what,
                &mut text,
                ptr::null_mut(),
            ))
            .unwrap();
            let end = (0..).take_while(|&at| *text.add(at) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(text, end))
        }
    }

    #[test]
    fn only_this_user_may_open_the_pipe() {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_io().build().unwrap();
        runtime.block_on(async {
            let name = format!(r"\\.\pipe\rollback-test-{}", std::process::id());
            let access = Access::current_user().unwrap();
            let mut server = access.create(&name, true).unwrap();
            assert!(access.create(&name, true).is_err());
            let rules = rules(&server);
            // A single name has access. It is the one of this user, as the client below gets in.
            assert_eq!(rules.matches("(A;").count(), 1, "{rules}");
            assert!(rules.contains("(ML;;") && rules.contains("NR"), "{rules}");

            let mut client = ClientOptions::new().open(&name).unwrap();
            server.connect().await.unwrap();
            let_client_see_the_end(&server).unwrap();
            client.write_all(b"a").await.unwrap();
            assert_eq!(server.read_u8().await.unwrap(), b'a');
            // As when an interface follows another one.
            access.create(&name, false).unwrap();
        });
    }
}
