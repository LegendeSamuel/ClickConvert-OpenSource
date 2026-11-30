//! Calls the installed menu command the way Explorer does: activate the packaged COM class (dllhost surrogate),
//! read the title, then Invoke with the files given on the command line. Exit code 0 = command works.
use windows::core::{HSTRING, Result};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{IExplorerCommand, IShellItemArray, SHCreateShellItemArrayFromIDLists, SHParseDisplayName};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;

const CLSID: windows::core::GUID = windows::core::GUID::from_u128(0xFBB8AF81_3080_481A_AC98_49F1BED40AAD);

fn main() -> Result<()> {
    let files: Vec<String> = std::env::args().skip(1).collect();
    assert!(!files.is_empty(), "usage: verify <file>...");
    // SAFETY: standard COM activation and calls on this thread's STA; PIDLs are freed after the array is built.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let cmd: IExplorerCommand = CoCreateInstance(&CLSID, None, CLSCTX_LOCAL_SERVER)?;
        let mut pidls: Vec<*mut ITEMIDLIST> = Vec::new();
        for f in &files {
            let mut p = std::ptr::null_mut();
            SHParseDisplayName(&HSTRING::from(f.as_str()), None, &mut p, 0, None)?;
            pidls.push(p);
        }
        let ptrs: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const _).collect();
        let items: IShellItemArray = SHCreateShellItemArrayFromIDLists(&ptrs)?;
        pidls.iter().for_each(|p| CoTaskMemFree(Some(*p as *const _)));
        let title = cmd.GetTitle(&items)?;
        println!("title: {}", title.to_string().unwrap_or_default());
        CoTaskMemFree(Some(title.0 as *const _));
        println!("state: {}", cmd.GetState(&items, false.into())?);
        cmd.Invoke(&items, None)?;
        println!("invoke: ok");
    }
    Ok(())
}
