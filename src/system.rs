//! What Windows does for the client: secrets, random numbers, opening pages.
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HGLOBAL, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::Security::Credentials::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{CreateMutexW, INFINITE, ReleaseMutex, WaitForSingleObject};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut hash = [0; 32];
    unsafe { let _ = BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut hash); }
    hash
}

pub fn base64url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    bytes.chunks(3).flat_map(|c| {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        (0..=c.len()).map(move |i| LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char)
    }).collect()
}

/// 64 letters that nobody can guess.
pub fn random_text() -> String {
    let mut bytes = [0; 48];
    let done = unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    assert!(done.is_ok(), "no random numbers");
    base64url(&bytes)
}

/// Under this name Windows knows the client. A test copy gets another one, so that it does not touch the real one.
pub fn name() -> String { std::env::var("RUSTIFY_NAME").unwrap_or("Rustify".into()) }

/// Waits (`tries` times 0.2 seconds) until no client runs any more.
pub fn alone(tries: u32) -> bool {
    unsafe {
        let Ok(mutex) = CreateMutexW(None, false, &HSTRING::from(format!("Local\\{}", name()))) else { return false };
        let free = (0..tries).any(|_| matches!(WaitForSingleObject(mutex, 200), WAIT_OBJECT_0 | WAIT_ABANDONED));
        let _ = (ReleaseMutex(mutex), CloseHandle(mutex));
        free
    }
}

/// The sign-in to the Web API lies in the Credential Manager of Windows under the name "Rustify".
pub fn read_secret(name: &str) -> Option<String> {
    unsafe {
        let mut found = std::ptr::null_mut();
        CredReadW(&HSTRING::from(name), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let c = &*found;
        let text = String::from_utf8(std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()).ok();
        CredFree(found as _);
        text
    }
}

pub fn keep_secret(name: &str, secret: &str) {
    unsafe {
        let name = HSTRING::from(name);
        if secret.is_empty() { let _ = CredDeleteW(&name, CRED_TYPE_GENERIC, None); return; }
        let mut bytes = secret.as_bytes().to_vec();
        let credential = CREDENTIALW { Type: CRED_TYPE_GENERIC, TargetName: PWSTR(name.as_ptr() as _), CredentialBlobSize: bytes.len() as u32, CredentialBlob: bytes.as_mut_ptr(), Persist: CRED_PERSIST_LOCAL_MACHINE, UserName: PWSTR(name.as_ptr() as _), LastWritten: FILETIME::default(), ..Default::default() };
        let _ = CredWriteW(&credential, 0);
    }
}

/// Opens a page in the browser or a folder in the Explorer.
pub fn open(what: &str) { if trial() { return; } unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL); } }

static LOG: std::sync::Mutex<Option<(std::fs::File, std::time::Instant)>> = std::sync::Mutex::new(None);

/// Begins a new log; the one of the last start is kept beside it.
pub fn open_log(file: &std::path::Path) {
    let _ = std::fs::create_dir_all(file.parent().unwrap());
    let _ = std::fs::rename(file, file.with_extension("old.log"));
    *LOG.lock().unwrap() = std::fs::File::create(file).ok().map(|f| (f, std::time::Instant::now()));
}
/// Notes a line with the seconds since the start. Never keys or tokens.
pub fn log(words: &str) {
    use std::io::Write;
    if let Some((file, begin)) = LOG.lock().unwrap().as_mut() && file.metadata().is_ok_and(|m| m.len() < 4 << 20) { let _ = writeln!(file, "{:9.2} {words}", begin.elapsed().as_secs_f32()); }
}

/// Calls `changed` whenever a file in the folder changes.
pub fn watch(folder: &std::path::Path, changed: impl Fn() + Send + 'static) {
    let folder = HSTRING::from(folder.as_os_str());
    std::thread::spawn(move || unsafe {
        let Ok(change) = FindFirstChangeNotificationW(&folder, false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME) else { return };
        while WaitForSingleObject(change, INFINITE) == WAIT_OBJECT_0 {
            std::thread::sleep(std::time::Duration::from_millis(100)); // the editor is still writing
            changed();
            if FindNextChangeNotification(change).is_err() { return; }
        }
    });
}

const TEXT: u32 = 13; // CF_UNICODETEXT

/// The trials neither touch the real clipboard nor open anything.
fn trial() -> bool { cfg!(feature = "demo") && std::env::var_os("RUSTIFY_COPIED").is_some() }

/// Puts a file into the clipboard, as the Explorer does.
pub fn copy_file(path: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::DROPFILES;
    if trial() { return true; }
    let units: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let head = size_of::<DROPFILES>();
    unsafe {
        if OpenClipboard(None).is_err() { return false; }
        let _ = EmptyClipboard();
        let done = GlobalAlloc(GMEM_MOVEABLE, head + units.len() * 2).is_ok_and(|memory| {
            let start = GlobalLock(memory) as *mut u8;
            (start as *mut DROPFILES).write_unaligned(DROPFILES { pFiles: head as u32, fWide: true.into(), ..Default::default() });
            std::ptr::copy_nonoverlapping(units.as_ptr() as *const u8, start.add(head), units.len() * 2);
            let _ = GlobalUnlock(memory);
            SetClipboardData(15, Some(HANDLE(memory.0))).is_ok() // CF_HDROP
        });
        let _ = CloseClipboard();
        done
    }
}

pub fn copy(text: &str) {
    if trial() { return; }
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(None).is_err() { return; }
        let _ = EmptyClipboard();
        if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) {
            std::ptr::copy_nonoverlapping(units.as_ptr(), GlobalLock(memory) as *mut u16, units.len());
            let _ = GlobalUnlock(memory);
            let _ = SetClipboardData(TEXT, Some(HANDLE(memory.0)));
        }
        let _ = CloseClipboard();
    }
}

/// Whether a password manager has copied it.
pub fn copied_secretly() -> bool { unsafe { IsClipboardFormatAvailable(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"))).is_ok() } }

/// Opens the clipboard to read it. Another program may hold it for a moment, above all right after something was copied.
fn open_clipboard() -> bool { (0..10).any(|n| { if n > 0 { std::thread::sleep(std::time::Duration::from_millis(5)); } unsafe { OpenClipboard(None).is_ok() } }) }

/// The page from which the browser copied it; Firefox tells only the site.
pub fn copied_from() -> String {
    #[cfg(feature = "demo")]
    if trial() { return std::env::var("RUSTIFY_COPIED_FROM").unwrap_or_default(); }
    unsafe {
        if !open_clipboard() { return String::new(); }
        let page = [w!("Chromium internal source URL"), w!("text/x-moz-url-priv")].into_iter().find_map(|kind| GetClipboardData(RegisterClipboardFormatW(kind)).ok()).map(|data| {
            let memory = HGLOBAL(data.0);
            let bytes = std::slice::from_raw_parts(GlobalLock(memory) as *const u8, GlobalSize(memory)).to_vec();
            let _ = GlobalUnlock(memory);
            address(&bytes)
        });
        let _ = CloseClipboard();
        page.unwrap_or_default()
    }
}
/// An address has only plain letters: with two bytes for each every other one is zero.
fn address(bytes: &[u8]) -> String {
    let step = if bytes.get(1) == Some(&0) { 2 } else { 1 };
    bytes.iter().step_by(step).take_while(|b| **b != 0).map(|b| *b as char).collect()
}

pub fn paste() -> String {
    #[cfg(feature = "demo")]
    if let Ok(words) = std::env::var("RUSTIFY_COPIED") { return words; } // the trials leave the real clipboard alone
    unsafe {
        if !open_clipboard() { return String::new(); }
        let text = GetClipboardData(TEXT).ok().map(|data| {
            let memory = HGLOBAL(data.0);
            let text = PCWSTR(GlobalLock(memory) as _).to_string().unwrap_or_default();
            let _ = GlobalUnlock(memory);
            text
        });
        let _ = CloseClipboard();
        text.unwrap_or_default()
    }
}

/// A picture that was copied: from a browser, as a screenshot, or as a file.
pub fn paste_picture() -> Option<Vec<u8>> {
    unsafe {
        OpenClipboard(None).ok()?;
        let bytes = |format: u32| GetClipboardData(format).ok().map(|data| {
            let memory = HGLOBAL(data.0);
            let bytes = std::slice::from_raw_parts(GlobalLock(memory) as *const u8, GlobalSize(memory)).to_vec();
            let _ = GlobalUnlock(memory);
            bytes
        });
        let file = || GetClipboardData(15).ok().and_then(|data| { // CF_HDROP
            let mut name = vec![0; 1024];
            let long = windows::Win32::UI::Shell::DragQueryFileW(windows::Win32::UI::Shell::HDROP(data.0), 0, Some(&mut name)) as usize;
            std::fs::read(String::from_utf16_lossy(&name[..long])).ok()
        });
        let found = bytes(RegisterClipboardFormatW(w!("PNG"))).or_else(|| bytes(8).and_then(|b| bitmap_file(&b))).or_else(file); // 8: CF_DIB
        let _ = CloseClipboard();
        found
    }
}

/// Puts the head of a BMP file before a picture from the clipboard.
fn bitmap_file(picture: &[u8]) -> Option<Vec<u8>> {
    let n = |at: usize| Some(u32::from_le_bytes(picture.get(at..at + 4)?.try_into().ok()?));
    let (head, bits, packed, colors) = (n(0)?, n(12)? >> 16, n(16)?, n(32)?);
    let colors = if colors == 0 && bits <= 8 { 1 << bits } else { colors };
    let start = 14 + head + colors * 4 + if packed == 3 && head == 40 { 12 } else { 0 }; // three masks
    Some([b"BM", &(14 + picture.len() as u32).to_le_bytes()[..], &[0; 4], &start.to_le_bytes(), picture].concat())
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

/// Whether the client starts together with Windows; `Some` changes it.
pub fn autostart(set: Option<bool>) -> bool {
    let name = HSTRING::from(name());
    unsafe {
        if let Some(on) = set {
            if on { autostart_of(&std::env::current_exe().unwrap_or_default()); } else { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, &name); }
        }
        RegGetValueW(HKEY_CURRENT_USER, RUN, &name, RRF_RT_REG_SZ, None, None, None).is_ok()
    }
}

pub fn autostart_of(program: &std::path::Path) { note(&unsafe { RUN.to_string() }.unwrap_or_default(), &name(), &format!("\"{}\"", program.display())); }

/// Writes a line of text into the registry of this user.
pub fn note(key: &str, name: &str, value: &str) {
    let units: Vec<u16> = value.encode_utf16().chain([0]).collect();
    unsafe { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(units.as_ptr() as _), units.len() as u32 * 2); }
}
pub fn noted(key: &str, name: &str) -> Option<String> {
    let (mut units, mut size) = ([0u16; 1024], 2048);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(units.as_mut_ptr() as _), Some(&mut size)).ok().ok()?; }
    Some(String::from_utf16_lossy(&units[..(size as usize / 2).saturating_sub(1)]))
}
pub fn forget(key: &str) { unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)); } }

#[cfg(test)]
mod tests {
    use super::*;

    /// A console program that a window program starts without the flag opens a black window. Only Rustify itself and the explorer have none.
    #[test]
    fn no_program_opens_a_black_window() {
        let mut starts = 0;
        for file in ["src", "src/app"].iter().flat_map(|f| std::fs::read_dir(f).unwrap()).map(|f| f.unwrap().path()).filter(|f| f.is_file()) {
            let text = std::fs::read_to_string(&file).unwrap();
            for word in ["Command::", "Program::"] {
                for start in text.split(&format!("{word}new(")).skip(1) {
                    let start = start.split(';').next().unwrap();
                    let window = ["exe)", "&program)", "\"explorer.exe\")"].iter().any(|own| start.starts_with(own));
                    assert!(window || start.contains("creation_flags("), "{}: {start}", file.display());
                    starts += 1;
                }
            }
        }
        assert!(starts > 8, "{starts}");
    }

    #[test]
    fn the_page_of_a_copy_is_read_with_one_and_two_bytes() {
        assert_eq!(address(b"https://a.b/c\0rest"), "https://a.b/c");
        assert_eq!(address(&"https://a.b/c\0".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()), "https://a.b/c");
        assert_eq!(address(b""), "");
    }

    #[test]
    fn a_bitmap_from_the_clipboard_becomes_a_file() {
        unsafe { let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        for (packed, masks) in [(0u32, vec![]), (3, [0xff0000u32, 0xff00, 0xff].map(u32::to_le_bytes).concat())] {
            let head = [40u32, 2, 2, 32 << 16 | 1, packed, 16, 0, 0, 0, 0].map(u32::to_le_bytes).concat();
            let file = bitmap_file(&[head, masks, [10u8, 20, 30, 0].repeat(4)].concat()).unwrap();
            assert_eq!(crate::pictures::decode(&file, 2, 2).unwrap()[..3], [10, 20, 30]);
        }
        assert!(bitmap_file(b"short").is_none());
    }

    /// In a window station of its own, whose clipboard is not the one of the user.
    #[test]
    #[ignore = "has to run alone"]
    fn a_copied_picture_is_found() {
        #[link(name = "user32")]
        unsafe extern "system" { fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, security: *const u8) -> isize; fn SetProcessWindowStation(station: isize) -> i32; fn GetUserObjectInformationW(object: isize, what: i32, into: *mut u16, size: u32, needed: *mut u32) -> i32; }
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            let station = CreateWindowStationW(std::ptr::null(), 0, 0x37f, std::ptr::null());
            assert!(station != 0 && SetProcessWindowStation(station) != 0);
            let mut name = [0u16; 64];
            assert!(GetUserObjectInformationW(station, 2, name.as_mut_ptr(), 128, std::ptr::null_mut()) != 0);
            assert!(String::from_utf16_lossy(&name).starts_with("Service-")); // it is another clipboard indeed, the user's is in WinSta0
            let put = |format: u32, bytes: &[u8]| {
                OpenClipboard(None).unwrap();
                EmptyClipboard().unwrap();
                let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(memory) as *mut u8, bytes.len());
                let _ = GlobalUnlock(memory);
                SetClipboardData(format, Some(HANDLE(memory.0))).unwrap();
                CloseClipboard().unwrap();
            };
            let good = |what: &str| assert!(crate::pictures::cover(&paste_picture().expect(what)).is_ok(), "{what}");
            put(8, &[[40u32, 2, 2, 32 << 16 | 1, 0, 16, 0, 0, 0, 0].map(u32::to_le_bytes).concat(), [10u8, 20, 30, 0].repeat(4)].concat());
            good("a screenshot");
            put(RegisterClipboardFormatW(w!("PNG")), include_bytes!("../assets/demo.png"));
            good("from a browser");
            let file = format!("{}/assets/demo.png\0\0", env!("CARGO_MANIFEST_DIR"));
            put(15, &[[20u32, 0, 0, 0, 1].map(u32::to_le_bytes).concat(), file.encode_utf16().flat_map(u16::to_le_bytes).collect()].concat());
            good("a file");
            assert!(copy_file(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/demo.png"))));
            good("a file that was copied here");
            assert_eq!(copied_from(), "");
            put(RegisterClipboardFormatW(w!("Chromium internal source URL")), &"https://a.b/c\0".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
            assert_eq!(copied_from(), "https://a.b/c");
        }
    }

    #[test]
    fn pkce_example_from_the_standard() {
        assert_eq!(base64url(&sha256(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(random_text().len(), 64);
        assert_ne!(random_text(), random_text());
    }
}
