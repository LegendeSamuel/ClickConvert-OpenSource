//! Spike: a single IExplorerCommand ("Konvertieren…") for the Windows 11 top-level context menu.
//! Loaded by Explorer through the package's COM surrogate. Invoke writes the selected paths to
//! %LOCALAPPDATA%\RingConvertSpike\invoke.log and opens that log in Notepad.
#![allow(non_snake_case)]

use std::ffi::c_void;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::core::{implement, w, Interface, Ref, Result, BOOL, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_NOTIMPL, E_POINTER, S_FALSE, S_OK};
use windows::Win32::System::Com::{IBindCtx, IClassFactory, IClassFactory_Impl, CoTaskMemFree};
use windows::Win32::UI::Shell::{
    IEnumExplorerCommand, IExplorerCommand, IExplorerCommand_Impl, IShellItemArray, SHStrDupW, ShellExecuteW,
    ECF_DEFAULT, ECS_ENABLED, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub const CLSID_COMMAND: GUID = GUID::from_u128(0xFBB8AF81_3080_481A_AC98_49F1BED40AAD);

static LOCKS: AtomicU32 = AtomicU32::new(0);

fn dup(s: PCWSTR) -> Result<PWSTR> {
    // SAFETY: s is a valid NUL-terminated literal; Explorer frees the copy with CoTaskMemFree.
    unsafe { SHStrDupW(s) }
}

/// Filesystem paths of the selection; items without one (e.g. virtual folders) are skipped.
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

#[implement(IExplorerCommand)]
struct ConvertCommand;

impl IExplorerCommand_Impl for ConvertCommand_Impl {
    fn GetTitle(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
        dup(w!("Konvertieren…"))
    }
    fn GetIcon(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
        // shortcut: stock shell icon, upgrade to the app's own .ico in the real build
        dup(w!("shell32.dll,-16769"))
    }
    fn GetToolTip(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }
    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(CLSID_COMMAND)
    }
    fn GetState(&self, _items: Ref<IShellItemArray>, _slow: BOOL) -> Result<u32> {
        Ok(ECS_ENABLED.0 as u32)
    }
    fn Invoke(&self, items: Ref<IShellItemArray>, _ctx: Ref<IBindCtx>) -> Result<()> {
        let selected = paths(items.as_ref());
        let dir = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("RingConvertSpike");
        let log = dir.join("invoke.log");
        let written = std::fs::create_dir_all(&dir).and_then(|_| {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&log)?;
            writeln!(f, "invoke pid={} count={}", std::process::id(), selected.len())?;
            selected.iter().try_for_each(|p| writeln!(f, "  {p}"))
        });
        if written.is_err() {
            return Err(windows::Win32::Foundation::E_FAIL.into());
        }
        let log_w: Vec<u16> = log.as_os_str().encode_wide_nul();
        // SAFETY: both strings are NUL-terminated and outlive the call.
        unsafe { ShellExecuteW(None, w!("open"), w!("notepad.exe"), PCWSTR(log_w.as_ptr()), None, SW_SHOWNORMAL) };
        Ok(())
    }
    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }
    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

trait WideNul {
    fn encode_wide_nul(&self) -> Vec<u16>;
}
impl WideNul for std::ffi::OsStr {
    fn encode_wide_nul(&self) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        self.encode_wide().chain(Some(0)).collect()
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
    // shortcut: never unload while the surrogate lives; real build should count live objects
    if LOCKS.load(Ordering::SeqCst) == 0 { S_FALSE } else { S_OK }
}
