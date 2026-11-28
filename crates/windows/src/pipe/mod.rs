//! The local connection between the interface and the background program: a
//! named pipe that only the same user can open, and that the client checks
//! belongs to that user before saying anything.

mod identity;

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::FromRawHandle;
use std::thread;
use std::time::{Duration, Instant};

use malve_core::ipc::{self, Reply, Request};
use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FlushFileBuffers, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE,
};
use windows::core::PCWSTR;

/// No message is anywhere near this long.
const MAX_LINE: u64 = 64 * 1024;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn name(user: &str) -> String {
    format!(r"\\.\pipe\malve-control-{user}")
}

/// A pipe owned by this user, whose access list holds only that user.
fn create() -> windows::core::Result<HANDLE> {
    let user = identity::current_user()?;
    let wide_name = wide(&name(&user));
    let rules = wide(&format!("O:{user}D:P(A;;GA;;;{user})"));
    unsafe {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(rules.as_ptr()),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        let pipe = CreateNamedPipeW(
            PCWSTR(wide_name.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            Some(&attributes),
        );
        let result = if pipe.is_invalid() {
            Err(windows::core::Error::from_thread())
        } else {
            Ok(pipe)
        };
        LocalFree(Some(HLOCAL(descriptor.0)));
        result
    }
}

/// Answers requests, one at a time, until the process ends.
pub(crate) fn serve(
    mut answer: impl FnMut(Request) -> Option<Reply> + Send + 'static,
) -> Result<(), String> {
    // Fails if the name is taken: never share a channel someone else made.
    let handle = create().map_err(|e| {
        format!(
            "Could not open Malve's control channel. Another program may be holding it: {}",
            e.message()
        )
    })?;
    // SAFETY: a fresh handle that the File now owns for the process lifetime.
    let mut pipe = unsafe { File::from_raw_handle(handle.0) };
    let raw = handle.0 as isize;
    let run = move || {
        let handle = HANDLE(raw as *mut _);
        loop {
            // A client may already be waiting, which is also success.
            let connected = unsafe { ConnectNamedPipe(handle, None) };
            if connected.is_err_and(|e| e.code() != ERROR_PIPE_CONNECTED.to_hresult()) {
                thread::sleep(Duration::from_millis(200));
                let _ = unsafe { DisconnectNamedPipe(handle) };
                continue;
            }
            let mut line = String::new();
            let read = BufReader::new((&pipe).take(MAX_LINE)).read_line(&mut line);
            if read.is_ok()
                && let Ok(request) = ipc::decode::<Request>(&line)
                && let Some(reply) = answer(request)
                && pipe.write_all(ipc::encode(&reply).as_bytes()).is_ok()
            {
                // Waits until the client has read the reply.
                let _ = unsafe { FlushFileBuffers(handle) };
            }
            let _ = unsafe { DisconnectNamedPipe(handle) };
        }
    };
    thread::Builder::new()
        .name("malve-control".into())
        .spawn(run)
        .map(|_| ())
        .map_err(|e| format!("Could not start the control thread: {e}"))
}

/// Sends one request to the running Malve and returns its reply. Blocks, so
/// never call it on an interface thread.
pub fn send(request: Request) -> Result<Reply, String> {
    let started = Instant::now();
    let user = identity::current_user().map_err(|e| e.message())?;
    let mut pipe: File = loop {
        let opened = OpenOptions::new()
            .read(true)
            .write(true)
            // The server may learn who we are, never act as us.
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(name(&user));
        match opened {
            Ok(pipe) => break pipe,
            // 231: someone else is being served right now.
            Err(e) if e.raw_os_error() == Some(231) && started.elapsed().as_secs() < 2 => {
                thread::sleep(Duration::from_millis(15));
            }
            Err(_) => return Err("Malve is not running.".into()),
        }
    };
    if !identity::is_ours(&pipe) {
        return Err("The control channel belongs to another account. Not using it.".into());
    }
    let lost = |_| "Lost the connection to Malve.".to_string();
    pipe.write_all(ipc::encode(&request).as_bytes())
        .map_err(lost)?;
    let mut line = String::new();
    BufReader::new(pipe.take(MAX_LINE))
        .read_line(&mut line)
        .map_err(lost)?;
    ipc::decode(&line)
}
