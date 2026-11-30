//! "Konvertieren…" in the Windows 11 context menu. Runs in a dllhost surrogate with the package identity.
//! It does no conversion itself: Invoke sends the selection over the named pipe to ClickConvert.exe (starting it
//! from the package folder if it is not running) and lets it take the foreground.
#![allow(non_snake_case)]

#[path = "../../src-tauri/src/kinds.rs"]
mod kinds;

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::core::{implement, w, Interface, Ref, Result, BOOL, GUID, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_NOTIMPL, E_POINTER, GENERIC_WRITE, HMODULE,
    POINT, S_FALSE, S_OK,
};
use windows::Win32::Storage::FileSystem::{CreateFileW, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE, OPEN_EXISTING};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows::Win32::System::Pipes::{GetNamedPipeServerProcessId, WaitNamedPipeW};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::UI::Shell::{
    IEnumExplorerCommand, IExplorerCommand, IExplorerCommand_Impl, IShellItemArray, SHStrDupW, ECF_DEFAULT, ECS_ENABLED,
    ECS_HIDDEN, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, GetPhysicalCursorPos};

pub const CLSID_COMMAND: GUID = GUID::from_u128(0xFBB8AF81_3080_481A_AC98_49F1BED40AAD);
const APP_EXE: &str = "clickconvert.exe";
const START_TIMEOUT: Duration = Duration::from_secs(4);

static LOCKS: AtomicU32 = AtomicU32::new(0);

fn dup(s: PCWSTR) -> Result<PWSTR> {
    // SAFETY: s is a valid NUL-terminated literal; Explorer frees the copy with CoTaskMemFree.
    unsafe { SHStrDupW(s) }
}

/// Filesystem paths of the selection; items without one (virtual folders, phones) are skipped.
fn paths(items: Option<&IShellItemArray>) -> Vec<String> {
    let Some(items) = items else { return Vec::new() };
    // SAFETY: plain COM calls on a live array; each PWSTR is copied and then freed.
    unsafe {
        let n = items.GetCount().unwrap_or(0);
        (0..n)
            .filter_map(|i| items.GetItemAt(i).ok())
            .filter_map(|item| item.GetDisplayName(SIGDN_FILESYSPATH).ok())
            .map(|p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const c_void));
                s
            })
            .collect()
    }
}

/// Same formula as the app's ipc::pipe_name: one pipe per Windows session.
fn pipe_name() -> String {
    let mut session = 0u32;
    // SAFETY: writes one u32 for our own process id.
    let _ = unsafe { ProcessIdToSessionId(std::process::id(), &mut session) };
    format!(r"\\.\pipe\ClickConvert-{session}")
}

/// Folder of this DLL = the package folder, where ClickConvert.exe sits next to it.
fn own_dir() -> Option<PathBuf> {
    let mut module = HMODULE::default();
    let mut buf = [0u16; 32768];
    // SAFETY: looks up the module containing this function; the buffer length is passed along.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(own_dir as *const u16),
            &mut module,
        )
        .ok()?;
        let n = GetModuleFileNameW(Some(module), &mut buf) as usize;
        Path::new(&String::from_utf16_lossy(&buf[..n])).parent().map(Path::to_path_buf)
    }
}

/// Opens the app's pipe, starting the app once if nobody listens. Gives up after START_TIMEOUT.
fn connect() -> Result<windows::Win32::Foundation::HANDLE> {
    let name = HSTRING::from(pipe_name());
    let open = || {
        // SAFETY: opens our own named pipe for writing; the caller closes the handle.
        unsafe { CreateFileW(&name, GENERIC_WRITE.0, FILE_SHARE_NONE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }
    };
    if let Ok(h) = open() {
        return Ok(h);
    }
    let exe = own_dir().map(|d| d.join(APP_EXE)).ok_or_else(|| windows::core::Error::from(E_FAIL))?;
    std::process::Command::new(exe).spawn().map_err(|_| windows::core::Error::from(E_FAIL))?;
    let start = Instant::now();
    while start.elapsed() < START_TIMEOUT {
        // SAFETY: waits up to 100 ms for an instance of our pipe to become available.
        let _ = unsafe { WaitNamedPipeW(&name, 100) };
        if let Ok(h) = open() {
            return Ok(h);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(E_FAIL.into())
}

fn send(paths: &[String]) -> Result<()> {
    let mut cursor = POINT::default();
    // SAFETY: fills a stack POINT. Physical pixels, because dllhost is not DPI aware and GetCursorPos would be scaled.
    let _ = unsafe { GetPhysicalCursorPos(&mut cursor) };
    let msg = serde_json::json!({ "v": 1, "paths": paths, "cursor": [cursor.x, cursor.y] }).to_string();
    let pipe = connect()?;
    // SAFETY: the handle is a connected pipe client owned by this function and closed at the end.
    unsafe {
        let mut server = 0u32;
        if GetNamedPipeServerProcessId(pipe, &mut server).is_ok() {
            // We run inside the user's click, so we may pass the right to come to the front on to the app.
            let _ = AllowSetForegroundWindow(server);
        }
        let mut written = 0u32;
        let ok = WriteFile(pipe, Some(msg.as_bytes()), Some(&mut written), None).is_ok();
        let _ = CloseHandle(pipe);
        if ok { Ok(()) } else { Err(E_FAIL.into()) }
    }
}

#[implement(IExplorerCommand)]
struct ConvertCommand;

impl IExplorerCommand_Impl for ConvertCommand_Impl {
    fn GetTitle(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
        dup(w!("Konvertieren…"))
    }
    fn GetIcon(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
        let icon = own_dir().map(|d| d.join(APP_EXE)).map(|p| format!("{},0", p.display())).unwrap_or_default();
        let wide = HSTRING::from(icon);
        // SAFETY: wide is NUL-terminated and outlives the call.
        unsafe { SHStrDupW(PCWSTR(wide.as_ptr())) }
    }
    fn GetToolTip(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }
    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(CLSID_COMMAND)
    }
    /// Only shown when at least one selected file is a format ClickConvert knows.
    fn GetState(&self, items: Ref<IShellItemArray>, _slow: BOOL) -> Result<u32> {
        let known = paths(items.as_ref()).iter().any(|p| kinds::kind_of(Path::new(p)).0 != kinds::Kind::Other);
        Ok(if known { ECS_ENABLED.0 as u32 } else { ECS_HIDDEN.0 as u32 })
    }
    fn Invoke(&self, items: Ref<IShellItemArray>, _ctx: Ref<IBindCtx>) -> Result<()> {
        let selected = paths(items.as_ref());
        if selected.is_empty() {
            return Ok(());
        }
        send(&selected)
    }
    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }
    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<windows::core::IUnknown>, riid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if out.is_null() || riid.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: out checked non-null above.
        unsafe { *out = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let cmd: IExplorerCommand = ConvertCommand.into();
        // SAFETY: riid/out are valid per the COM contract.
        unsafe { cmd.query(riid, out).ok() }
    }
    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::SeqCst);
        } else {
            LOCKS.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

#[no_mangle]
extern "system" fn DllGetClassObject(clsid: *const GUID, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if clsid.is_null() || riid.is_null() || out.is_null() {
        return E_POINTER;
    }
    // SAFETY: pointers checked non-null; COM guarantees they are valid.
    unsafe {
        *out = std::ptr::null_mut();
        if *clsid != CLSID_COMMAND {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory.into();
        factory.query(riid, out)
    }
}

#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    // shortcut: never unload while the surrogate lives; counting live objects only matters for in-proc use
    if LOCKS.load(Ordering::SeqCst) == 0 { S_FALSE } else { S_OK }
}
