//! When the client falls over: why is noted, and a window of its own (`--fell`) tells it and offers to send that to the developer.
//! It is a plain window of Windows in another process, so it comes even if nothing of the client works any more.
use crate::system;
use crate::web_api::encode;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{OnceLock, atomic::{AtomicBool, Ordering}};
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HRESULT, HSTRING, PCWSTR, s, w};

const NEW: &str = "https://github.com/Midasikkk/Rustify/issues/new";
const LONGEST: usize = 2000; // letters: Windows opens no longer address
const LINES: usize = 40;

static HOME: OnceLock<PathBuf> = OnceLock::new();
static FELL: AtomicBool = AtomicBool::new(false);

fn file(home: &Path) -> PathBuf { home.join("data").join("fall.txt") }

/// From now on the client does not close without a word.
pub fn watch(home: &Path) {
    let _ = HOME.set(home.to_path_buf());
    std::panic::set_hook(Box::new(|info| {
        fell(&info.to_string());
        unsafe { let _ = TerminateProcess(GetCurrentProcess(), 101); }
    }));
    unsafe { SetUnhandledExceptionFilter(Some(fault)); }
}

/// A fault outside of Rust, for example in the graphics driver.
unsafe extern "system" fn fault(about: *const EXCEPTION_POINTERS) -> i32 {
    unsafe {
        let record = &*(*about).ExceptionRecord;
        let (mut module, mut name) = (HMODULE::default(), [0; 260]);
        let _ = GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, PCWSTR(record.ExceptionAddress as _), &mut module);
        let length = GetModuleFileNameW(Some(module), &mut name) as usize;
        let name = String::from_utf16_lossy(&name[..length]);
        fell(&format!("fault {:#x} in {}+{:#x}", record.ExceptionCode.0, name.rsplit('\\').next().unwrap_or_default(), (record.ExceptionAddress as usize).wrapping_sub(module.0 as usize)));
    }
    0 // Windows goes on as usual
}

/// Notes why the client ends and lets the window come.
pub fn fell(why: &str) {
    let Some(home) = HOME.get() else { return };
    if FELL.swap(true, Ordering::SeqCst) { return; }
    let log = std::fs::read_to_string(home.join("data/rustify.log")).unwrap_or_default();
    let _ = std::fs::write(file(home), report(why, &build(), &log));
    if let Ok(exe) = std::env::current_exe() { let _ = Command::new(exe).arg("--fell").creation_flags(0x0800_0000).spawn(); }
}

/// The number of this Windows.
fn build() -> String {
    let (mut words, mut size) = ([0u16; 32], 64);
    unsafe { let _ = RegGetValueW(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), w!("CurrentBuild"), RRF_RT_REG_SZ, None, Some(words.as_mut_ptr() as _), Some(&mut size)); }
    String::from_utf16_lossy(&words).trim_end_matches('\0').into()
}

fn report(why: &str, build: &str, log: &str) -> String {
    let lines: Vec<&str> = log.lines().collect();
    let last = lines[lines.len().saturating_sub(LINES)..].join("\n");
    format!("Rustify {}, Windows {build}\n{}\n\n{}\n", crate::update::MINE, private(why), private(&last))
}

/// The page is open to everybody: no names of songs, no addresses of lists, no folders of the user.
fn private(words: &str) -> String {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let words = if home.is_empty() { words.to_string() } else { words.replace(&home, "~") };
    let mut out = String::new();
    for line in words.split_inclusive('\n') {
        let (mut end, mut escaped, mut run) = (None, false, String::new());
        for c in line.chars().chain(['\0']) {
            if let Some(close) = end {
                if c == '\0' || c == '\n' || c == close && !escaped { out.push('…'); if c != '\0' { out.push(c); } end = None; }
                escaped = c == '\\' && !escaped;
                continue;
            }
            if c.is_ascii_alphanumeric() { run.push(c); continue; }
            out.push_str(if run.len() >= 20 { "…" } else { &run }); // the addresses of Spotify have 22 letters
            run.clear();
            if c != '\0' { out.push(c); }
            (end, escaped) = (match c { '"' => Some('"'), '«' => Some('»'), _ => None }, false);
        }
    }
    out
}

/// The page on GitHub where the report only has to be sent. The oldest lines of the log are left out until the address is short enough.
fn page(report: &str) -> String {
    let mut lines = report.lines();
    let head: Vec<&str> = lines.by_ref().take_while(|l| !l.is_empty()).collect();
    let version = head.first().and_then(|l| l.split(',').next()).unwrap_or_default();
    let start = format!("{NEW}?title={}&body=", encode(&trf!("Вылет: {version}", "Crash: {version}")));
    let (head, mut log): (String, Vec<&str>) = (head.join("\n").chars().take(400).collect(), lines.collect());
    loop {
        let address = format!("{start}{}", encode(&format!("{head}\n```\n{}\n```", log.join("\n"))));
        if address.len() <= LONGEST || log.is_empty() { return address; }
        log.remove(0);
    }
}

/// `--fell`: tells that the client has fallen over.
pub fn tell(home: &Path) {
    const AGAIN: i32 = 101;
    const SEND: i32 = 102;
    const SHOW: i32 = 103;
    let report = std::fs::read_to_string(file(home)).unwrap_or_default();
    loop {
        match ask(&[(AGAIN, tr!("Запустить снова", "Start again")), (SEND, tr!("Отправить отчёт разработчику\nОткроется страница GitHub, там останется подтвердить отправку", "Send a report to the developer\nA GitHub page opens, where you only confirm sending")), (SHOW, tr!("Показать файл отчёта\nЕго можно просто переслать, если нет аккаунта GitHub", "Show the report file\nYou can simply forward it if you have no GitHub account"))], &report) {
            AGAIN => { if let Ok(exe) = std::env::current_exe() { let _ = Command::new(exe).current_dir(home).spawn(); } return; }
            SEND => system::open(&page(&report)),
            SHOW => { let _ = Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", file(home).display())).spawn(); }
            _ => return,
        }
    }
}

type Dialog = unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;

/// The number of the button that was pressed.
fn ask(buttons: &[(i32, &str)], report: &str) -> i32 {
    let (title, words) = (HSTRING::from(system::name()), HSTRING::from(tr!("Rustify неожиданно закрылся", "Rustify closed unexpectedly")));
    let content = HSTRING::from(tr!("Отчёт поможет это исправить. В нём ошибка и последние строки журнала, без ключей и названий треков.", "The report will help to fix this. It contains the error and the last lines of the log, without keys or track names."));
    let (closed, opened) = (HSTRING::from(tr!("Что в отчёте", "What is in the report")), HSTRING::from(tr!("Скрыть отчёт", "Hide the report")));
    let (names, report) = (buttons.iter().map(|b| HSTRING::from(b.1)).collect::<Vec<_>>(), HSTRING::from(report));
    let buttons: Vec<TASKDIALOG_BUTTON> = buttons.iter().zip(&names).map(|(b, name)| TASKDIALOG_BUTTON { nButtonID: b.0, pszButtonText: PCWSTR(name.as_ptr()) }).collect();
    let config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32, dwFlags: TDF_USE_COMMAND_LINKS, dwCommonButtons: TDCBF_CLOSE_BUTTON, pszWindowTitle: PCWSTR(title.as_ptr()),
        Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: TD_ERROR_ICON }, pszMainInstruction: PCWSTR(words.as_ptr()), pszContent: PCWSTR(content.as_ptr()), cButtons: buttons.len() as u32, pButtons: buttons.as_ptr(),
        pszExpandedInformation: PCWSTR(report.as_ptr()), pszCollapsedControlText: PCWSTR(closed.as_ptr()), pszExpandedControlText: PCWSTR(opened.as_ptr()), ..Default::default()
    };
    unsafe {
        let mut pressed = 0;
        // only the newer one of the two libraries with this name has it (build.rs asks for that one)
        let dialog = LoadLibraryW(w!("comctl32.dll")).ok().and_then(|l| GetProcAddress(l, s!("TaskDialogIndirect"))).map(|f| std::mem::transmute::<_, Dialog>(f));
        if dialog.is_none_or(|d| d(&config, &mut pressed, std::ptr::null_mut(), std::ptr::null_mut()).is_err()) { MessageBoxW(None, &content, &words, MB_ICONERROR | MB_SETFOREGROUND); }
        pressed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_tells_what_happened_and_nothing_about_the_user() {
        let log = "     2.19 sound: track \"toy \\\"x\\\" robots\"\n     2.19 sound: Context(\"spotify:playlist:6QGekVBdjNUsEBMd6qrxdV\")\n     2.41 GET /playlists/6QGekVBdjNUsEBMd6qrxdV 200 905 ms\n     3.00 Тема «ночь»: файла нет\n     4.00 broken \"name\n     5.00 end";
        let got = report("panicked at src\\app.rs:497:76:\nalready borrowed", "26300", log);
        assert_eq!(got, format!("Rustify {}, Windows 26300\npanicked at src\\app.rs:497:76:\nalready borrowed\n\n     2.19 sound: track \"…\"\n     2.19 sound: Context(\"…\")\n     2.41 GET /playlists/… 200 905 ms\n     3.00 Тема «…»: файла нет\n     4.00 broken \"…\n     5.00 end\n", crate::update::MINE));
    }

    #[test]
    fn the_address_stays_short_and_keeps_the_error_and_the_newest_lines() {
        let log: String = (0..100).map(|n| format!("{n:9} sound: Position(ms: {n}, moving: true)\n")).collect();
        let address = page(&report("panicked at src\\app.rs:497:76:\nalready borrowed", "26300", &log));
        assert!(address.len() <= LONGEST && address.starts_with(NEW), "{}", address.len());
        assert!(address.contains("497%3A76") && address.contains("already%20borrowed") && address.contains("ms%3A%2099") && !address.contains("ms%3A%2060%2C"));
        assert!(page(&report(&"ж".repeat(5000), "1", "")).len() < 8000);
    }
}
