//! How the program puts itself on a computer and takes itself away again. The one file that is given away is the program itself.
use crate::system::{self, name};
use crate::update::MINE;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
use windows::Win32::UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, Result, w};

macro_rules! theme { ($name:literal) => { ($name, include_str!(concat!("../themes/", $name, ".ini"))) } }
const THEMES: [(&str, &str); 7] = [theme!("Звёздная ночь"), theme!("Cotton-candy"), theme!("Forest"), theme!("Galaxy"), theme!("Orange"), theme!("Sky"), theme!("Sunrise")];
const NO_WINDOW: u32 = 0x0800_0000;

/// The folder that has the program, its themes and its data: next to the program, or above it while it is being built.
pub fn home() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().skip(1).find(|p| p.join("themes").join(THEMES[0].0).with_extension("ini").is_file()).map(Path::to_path_buf)
}
/// Whether this is the copy that lies beside its source: it neither installs nor updates itself.
pub fn own(home: &Path) -> bool { home.join("Cargo.toml").exists() }

fn place(variable: &str, rest: &str) -> PathBuf { PathBuf::from(std::env::var_os(variable).unwrap_or_default()).join(rest) }
fn target() -> PathBuf { place("LOCALAPPDATA", "Programs").join(name()) }
fn shortcut() -> PathBuf { place("APPDATA", "Microsoft/Windows/Start Menu/Programs").join(name()).with_extension("lnk") }
fn entry() -> String { format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{}", name()) }

fn say(words: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT { unsafe { MessageBoxW(None, &HSTRING::from(words), &HSTRING::from(name()), style | MB_SETFOREGROUND) } }

/// The first start of the file that was given away.
pub fn install() {
    let home = target();
    let program = home.join("Rustify.exe");
    let put = || -> std::io::Result<()> {
        std::fs::create_dir_all(&home)?;
        // a running program cannot be written over, but it can be moved aside
        let old = home.join("Rustify.old.exe");
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::rename(&program, &old);
        std::fs::copy(std::env::current_exe()?, &program)?;
        refresh(&home)?;
        link(&program, &home).map_err(std::io::Error::other)?;
        Command::new(&program).current_dir(&home).spawn().map(|_| ())
    };
    if let Err(e) = put() { say(&format!("Rustify не установился: {e}"), MB_ICONERROR); }
}

/// After the installation and after every change of the version: the themes and the line in the list of programs.
pub fn refresh(home: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_file(home.join("Rustify.old.exe"));
    let mark = home.join("data/version.txt");
    if std::fs::read_to_string(&mark).is_ok_and(|v| v == MINE) { return Ok(()); }
    std::fs::create_dir_all(home.join("data"))?;
    write_themes(home)?;
    let program = home.join("Rustify.exe").display().to_string();
    for (key, value) in [("DisplayName", name()), ("DisplayVersion", MINE.into()), ("DisplayIcon", program.clone()), ("InstallLocation", home.display().to_string()), ("UninstallString", format!("\"{program}\" --uninstall"))] {
        system::note(&entry(), key, &value);
    }
    std::fs::write(mark, MINE)
}

fn write_themes(home: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(home.join("themes"))?;
    for (name, text) in THEMES { std::fs::write(home.join("themes").join(name).with_extension("ini"), text)?; }
    Ok(())
}

/// The shortcut in the Start menu. It carries the name by which Windows knows the media card and the button in the taskbar.
fn link(program: &Path, home: &Path) -> Result<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(program))?;
        link.SetWorkingDirectory(&HSTRING::from(home))?;
        link.SetDescription(w!("Музыка из Spotify"))?;
        let store: IPropertyStore = link.cast()?;
        store.SetValue(&PKEY_AppUserModel_ID, &name().as_str().into())?;
        store.Commit()?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(shortcut().as_path()), true)
    }
}

/// `--uninstall`: everything goes, with the songs in the cache and the sign-in.
pub fn remove(home: &Path) {
    if own(home) || home != target() { return; }
    if say("Удалить Rustify вместе с входом и музыкой в кэше?", MB_YESNO | MB_ICONQUESTION) != IDYES { return; }
    unsafe { if let Ok(window) = FindWindowW(&HSTRING::from(name()), None) { let _ = PostMessageW(Some(window), WM_CLOSE, Default::default(), Default::default()); } }
    let _ = system::alone(300);
    system::autostart(Some(false));
    system::keep_secret(&name(), "");
    system::forget(&entry());
    let _ = std::fs::remove_file(shortcut());
    // the program itself can only be deleted when it has ended
    let command = format!("/d /q /c \"for /l %i in (1,1,20) do (if exist \"{0}\" (ping -n 2 127.0.0.1 >nul & rmdir /s /q \"{0}\"))\"", home.display());
    let _ = Command::new("cmd.exe").raw_arg(command).current_dir(std::env::temp_dir()).creation_flags(NO_WINDOW).spawn();
}

const FAMILIES: [(&str, [&str; 2]); 2] = [("SpotifyMixUI", ["Regular", "Bold"]), ("SpotifyMixUITitle", ["Bold", "Extrabold"])];
const SCRIPTS: [&str; 6] = ["", "-Cyrl", "-Grek", "-Hebr", "-Arab", "-Thai"];

/// Takes the fonts from the Spotify of this computer, once. They belong to Spotify and are never given away with the program.
pub fn fonts(home: &Path) {
    let (out, spotify) = (home.join("assets/spotify"), place("APPDATA", "Spotify/Apps"));
    if out.join("SpotifyMixUI-Regular.ttf").exists() { return; }
    let unpacked = home.join("data/fonts");
    let mut from = spotify.join("xpui/fonts");
    if !from.is_dir() {
        let archive = spotify.join("xpui.spa");
        if !archive.is_file() || std::fs::create_dir_all(&unpacked).is_err() { return; }
        let tar = place("SystemRoot", "System32/tar.exe");
        let _ = Command::new(tar).arg("-xf").arg(archive).arg("-C").arg(&unpacked).arg("fonts/SpotifyMixUI*").creation_flags(NO_WINDOW).status();
        from = unpacked.join("fonts");
    }
    let done = (|| -> Result<()> {
        std::fs::create_dir_all(&out)?;
        // the one that is looked for above comes last: then all of them are there
        for (family, weights) in FAMILIES.iter().rev() { for script in SCRIPTS.iter().rev() { for weight in weights.iter().rev() {
            let name = format!("{family}{script}-{weight}");
            std::fs::write(out.join(&name).with_extension("ttf"), unpack(&std::fs::read(from.join(name).with_extension("woff2"))?)?)?;
        } } }
        Ok(())
    })();
    system::log(&format!("fonts of Spotify: {done:?}"));
    if done.is_err() { let _ = std::fs::remove_dir_all(&out); }
    let _ = std::fs::remove_dir_all(&unpacked);
}

/// A font from the form for web pages to the one for Windows.
fn unpack(woff2: &[u8]) -> Result<Vec<u8>> {
    unsafe {
        let write: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let stream = write.UnpackFontFile(DWRITE_CONTAINER_TYPE_WOFF2, woff2.as_ptr() as _, woff2.len() as u32)?;
        let size = stream.GetFileSize()?;
        let (mut start, mut context) = (std::ptr::null_mut(), std::ptr::null_mut());
        stream.ReadFileFragment(&mut start, 0, size, &mut context)?;
        let font = std::slice::from_raw_parts(start as *const u8, size as usize).to_vec();
        stream.ReleaseFileFragment(context);
        Ok(font)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_is_given_away() {
        let mut files: Vec<String> = std::fs::read_dir("themes").unwrap().map(|f| f.unwrap().path().file_stem().unwrap().to_str().unwrap().to_string()).collect();
        let mut inside: Vec<String> = THEMES.iter().map(|t| t.0.to_string()).collect();
        (files.sort(), inside.sort());
        assert_eq!(files, inside);
    }

    #[test]
    fn a_new_version_renews_its_own_themes_only() {
        let home = std::env::temp_dir().join(format!("rustify-themes-{}", std::process::id()));
        std::fs::create_dir_all(home.join("themes")).unwrap();
        std::fs::write(home.join("themes/Sky.ini"), "old").unwrap();
        std::fs::write(home.join("themes/Mine.ini"), "mine").unwrap();
        write_themes(&home).unwrap();
        assert_eq!(std::fs::read_to_string(home.join("themes/Mine.ini")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(home.join("themes/Sky.ini")).unwrap(), include_str!("../themes/Sky.ini"));
        std::fs::remove_dir_all(home).unwrap();
    }
}
