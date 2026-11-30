//! Named pipe the context-menu DLL writes the selection into. One JSON message per connection:
//! `{"v":1,"paths":["C:\\..."],"cursor":[x,y]}`. The pipe is a trust boundary, so every message is validated.

use serde::Deserialize;
use std::path::Path;
use tauri::AppHandle;
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{ReadFile, PIPE_ACCESS_INBOUND};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;

const MAX_MESSAGE: usize = 4 * 1024 * 1024;
const MAX_PATHS: usize = 10_000;

/// `\\.\pipe\ClickConvert-<session>`: one per logged-in Windows session, same formula in the menu DLL.
pub fn pipe_name() -> String {
    let mut session = 0u32;
    // SAFETY: writes one u32 for our own process id.
    let _ = unsafe { ProcessIdToSessionId(std::process::id(), &mut session) };
    format!(r"\\.\pipe\ClickConvert-{session}")
}

#[derive(Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct OpenRequest {
    v: u8,
    paths: Vec<String>,
    cursor: (i32, i32),
}

/// Parses and checks one message: version 1, 1..=10 000 absolute paths that exist.
fn parse(bytes: &[u8]) -> Result<(Vec<String>, (i32, i32)), String> {
    let req: OpenRequest = serde_json::from_slice(bytes).map_err(|e| format!("bad message: {e}"))?;
    if req.v != 1 {
        return Err(format!("unsupported version {}", req.v));
    }
    if req.paths.is_empty() || req.paths.len() > MAX_PATHS {
        return Err(format!("{} paths", req.paths.len()));
    }
    if let Some(bad) = req.paths.iter().find(|p| !Path::new(p).is_absolute() || !Path::new(p).exists()) {
        return Err(format!("not an existing absolute path: {bad}"));
    }
    Ok((req.paths, req.cursor))
}

fn read_all(pipe: HANDLE) -> Vec<u8> {
    let mut data = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let mut n = 0u32;
        // SAFETY: reads into a stack buffer of the given length from a connected pipe handle.
        let ok = unsafe { ReadFile(pipe, Some(&mut buf), Some(&mut n), None) }.is_ok();
        if !ok || n == 0 || data.len() + n as usize > MAX_MESSAGE {
            return data; // client closed (broken pipe) = end of message
        }
        data.extend_from_slice(&buf[..n as usize]);
    }
}

/// Serves the pipe forever on a background thread.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let name = HSTRING::from(pipe_name());
        trace!("pipe: serving {name}");
        loop {
            // SAFETY: creates one instance of our own pipe; the handle is closed below on every path.
            let pipe = unsafe {
                CreateNamedPipeW(
                    &name,
                    PIPE_ACCESS_INBOUND,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    0,
                    64 * 1024,
                    0,
                    None,
                )
            };
            if pipe.is_invalid() {
                trace!("pipe create failed: {:?}", unsafe { GetLastError() });
                std::thread::sleep(std::time::Duration::from_secs(1));
                continue;
            }
            // SAFETY: blocking connect on the handle created above.
            let connected = unsafe { ConnectNamedPipe(pipe, None) }.is_ok() || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
            let message = if connected { read_all(pipe) } else { Vec::new() };
            // SAFETY: the handle is ours and not used after this.
            unsafe {
                let _ = DisconnectNamedPipe(pipe);
                let _ = CloseHandle(pipe);
            }
            trace!("pipe: {} bytes", message.len());
            match parse(&message) {
                Ok((paths, cursor)) => crate::picker::open(&app, paths, cursor),
                Err(e) => trace!("pipe message rejected: {e}"),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::parse;

    fn msg(paths: &str) -> Vec<u8> {
        format!(r#"{{"v":1,"paths":{paths},"cursor":[10,-20]}}"#).into_bytes()
    }

    #[test]
    fn accepts_existing_absolute_paths() {
        let exe = std::env::current_exe().unwrap().to_string_lossy().replace('\\', "\\\\");
        let (paths, cursor) = parse(&msg(&format!(r#"["{exe}"]"#))).unwrap();
        assert_eq!(paths.len(), 1);
        assert_eq!(cursor, (10, -20));
    }

    #[test]
    fn rejects_bad_messages() {
        assert!(parse(b"not json").is_err());
        assert!(parse(&msg("[]")).is_err(), "empty selection");
        assert!(parse(&msg(r#"["relative.png"]"#)).is_err());
        assert!(parse(&msg(r#"["C:\\does\\not\\exist.png"]"#)).is_err());
        assert!(parse(br#"{"v":2,"paths":["C:\\"],"cursor":[0,0]}"#).is_err());
        assert!(parse(br#"{"v":1,"paths":["C:\\"],"cursor":[0,0],"run":"calc"}"#).is_err(), "unknown fields");
    }
}
