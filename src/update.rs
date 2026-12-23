//! New versions. They lie on the page of the project on GitHub: an installed copy fetches them (`--look`) and puts them in place (`--replace`).
use crate::system::{self, sha256};
use serde_json::Value;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

const LATEST: &str = "https://api.github.com/repos/Midasikkk/Rustify/releases/latest";
const FILE: &str = "Rustify-Setup.exe";
pub const MINE: &str = env!("CARGO_PKG_VERSION");
const PAUSE: Duration = Duration::from_secs(30 * 60);
const TRIAL: u32 = 100; // tenths of a second in which a new version must not fall over

type Problem = Box<dyn std::error::Error + Send + Sync>;

pub fn number(version: &str) -> Option<[u32; 3]> { version.trim().split('.').map(|n| n.parse().ok()).collect::<Option<Vec<u32>>>()?.try_into().ok() }

/// The newest `Rustify-1.2.3.exe` in a folder.
fn newest(folder: &Path) -> Option<(String, PathBuf)> {
    std::fs::read_dir(folder).ok()?.flatten().filter_map(|f| {
        let version = f.file_name().to_str()?.strip_prefix("Rustify-")?.strip_suffix(".exe")?.to_string();
        number(&version).map(|_| (version, f.path()))
    }).max_by_key(|f| number(&f.0))
}

fn folder(home: &Path) -> PathBuf { home.join("data/update") }
/// The version that fell over here. It is not offered again, a later one is.
fn failed(home: &Path) -> String { std::fs::read_to_string(folder(home).join("failed.txt")).unwrap_or_default() }

/// The version that lies ready to be put in place.
pub fn waiting(home: &Path) -> Option<(String, PathBuf)> { newest(&folder(home)).filter(|f| number(&f.0) > number(MINE) && f.0 != failed(home)) }

/// The version, the address and the SHA-256 of the program in GitHub's answer, if it is newer than `have`.
fn offer(answer: &Value, have: &str) -> Option<(String, String, String)> {
    let version = answer["tag_name"].as_str()?.trim_start_matches('v').to_string();
    if number(&version)? <= number(have)? { return None; }
    let file = answer["assets"].as_array()?.iter().find(|a| a["name"] == FILE)?;
    Some((version, file["browser_download_url"].as_str()?.into(), file["digest"].as_str()?.strip_prefix("sha256:")?.into()))
}

fn ask(have: &str) -> Result<Option<(String, Vec<u8>)>, Problem> {
    let agent = crate::web_api::agent();
    let get = |address: &str| -> Result<Vec<u8>, Problem> {
        let mut answer = agent.get(address).config().timeout_global(Some(Duration::from_secs(20 * 60))).build().call()?;
        if answer.status() != 200 { return Err(format!("the server answers {}", answer.status()).into()); }
        Ok(answer.body_mut().with_config().limit(200 << 20).read_to_vec()?)
    };
    let latest = std::env::var("RUSTIFY_UPDATES").unwrap_or(LATEST.into()); // a test has its own
    let Some((version, address, sum)) = offer(&serde_json::from_slice(&get(&latest)?)?, have) else { return Ok(None) };
    let program = get(&address)?;
    if !program.starts_with(b"MZ") || sha256(&program).map(|b| format!("{b:02x}")).concat() != sum { return Err("the file is broken".into()); }
    Ok(Some((version, program)))
}

/// `--look`: looks for a newer version. A short run of its own, so that the player does not keep the memory for it.
pub fn look(home: &Path) {
    let folder = folder(home);
    let ready = waiting(home).map(|f| f.0).unwrap_or_default();
    let have = [MINE.to_string(), ready, failed(home)].into_iter().max_by_key(|v| number(v)).unwrap();
    let found = ask(&have);
    let words = match &found { Ok(Some(f)) => format!("found {}", f.0), Ok(None) => format!("nothing newer than {have}"), Err(e) => format!("no answer: {e}") };
    let _ = std::fs::create_dir_all(&folder);
    let _ = std::fs::write(folder.join("last.txt"), words);
    if let Ok(Some((version, program))) = found {
        for old in std::fs::read_dir(&folder).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "exe")) { let _ = std::fs::remove_file(old.path()); }
        let part = folder.join("part");
        if std::fs::write(&part, program).is_ok() { let _ = std::fs::rename(part, folder.join(format!("Rustify-{version}.exe"))); }
    }
}

fn this(how: &str) -> std::io::Result<Child> { Command::new(std::env::current_exe()?).arg(how).creation_flags(0x0800_0000).spawn() }

/// Looks for a new version now and then, and tells when one is ready.
pub fn watch(home: PathBuf, tell: impl Fn() + Send + 'static) {
    std::thread::spawn(move || loop {
        if waiting(&home).is_some() { tell(); }
        if let Ok(mut look) = this("--look") { let _ = look.wait(); }
        if waiting(&home).is_some() { tell(); }
        std::thread::sleep(PAUSE);
    });
}

/// Begins the change of the version. The client has to close now.
pub fn begin() -> bool { this("--replace").is_ok() }

/// `--replace`: puts the new version in place when the client has closed, and takes it back if it falls over at once.
pub fn replace(home: &Path) {
    let _ = system::alone(300);
    let (program, old) = (home.join("Rustify.exe"), home.join("Rustify.old.exe"));
    let start = || Command::new(&program).current_dir(home).spawn();
    let _ = std::fs::remove_file(&old);
    let Some((version, new)) = waiting(home) else { let _ = start(); return };
    if std::fs::rename(&program, &old).is_err() { let _ = start(); return; }
    let good = std::fs::rename(&new, &program).is_ok() && start().is_ok_and(|mut child| {
        for _ in 0..TRIAL {
            if let Ok(Some(end)) = child.try_wait() { return end.success(); }
            std::thread::sleep(Duration::from_millis(100));
        }
        true
    });
    if good { return; }
    let _ = std::fs::write(folder(home).join("failed.txt"), version);
    let _ = std::fs::remove_file(&program);
    let _ = std::fs::rename(&old, &program);
    let _ = start();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("rustify-{name}-{}", std::process::id()));
        std::fs::create_dir_all(folder(&home)).unwrap();
        home
    }

    #[test]
    fn versions_are_numbers() {
        assert!(number("0.10.0") > number("0.9.9") && number("1.0.0") > number("0.99.99"));
        assert_eq!((number("1.2"), number("1.2.x"), number("Setup"), number("")), (None, None, None, None));
        assert!(number(MINE).is_some());
    }

    #[test]
    fn only_a_newer_version_that_has_not_failed_is_offered() {
        let home = place("offered");
        let put = |file: &str| std::fs::write(folder(&home).join(file), "MZ").unwrap();
        assert_eq!(waiting(&home), None);
        put("Rustify-0.0.1.exe"); put("Rustify-Setup.exe"); put("part");
        assert_eq!(waiting(&home), None);
        put("Rustify-900.9.0.exe"); put("Rustify-900.10.0.exe");
        assert_eq!(waiting(&home).unwrap().0, "900.10.0");
        put("failed.txt");
        std::fs::write(folder(&home).join("failed.txt"), "900.10.0").unwrap();
        assert_eq!(waiting(&home), None);
        put("Rustify-900.10.1.exe");
        assert_eq!(waiting(&home).unwrap().0, "900.10.1");
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_newer_version_is_found_in_the_answer_of_github() {
        let answer = |tag: &str, name: &str| serde_json::json!({ "tag_name": tag, "assets": [{ "name": "notes.txt" }, { "name": name, "browser_download_url": "https://there", "digest": "sha256:ab" }] });
        assert_eq!(offer(&answer("v1.2.0", FILE), "1.1.9"), Some(("1.2.0".into(), "https://there".into(), "ab".into())));
        assert_eq!(offer(&answer("v1.2.0", FILE), "1.2.0"), None);
        assert_eq!(offer(&answer("v1.2.0", "other.exe"), "1.1.9"), None);
        assert_eq!(offer(&answer("beta", FILE), "1.1.9"), None);
        assert_eq!(offer(&serde_json::json!({ "message": "Not Found" }), "1.1.9"), None);
    }
}
