//! New versions. The client on the user's own computer gives them away, the copy of a friend fetches them (`--look`)
//! and puts them in place (`--replace`). Both computers find each other by the key of the first one, wherever it is.
use crate::system::{self, log, name};
use iroh::{Endpoint, EndpointId, SecretKey, endpoint::presets};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

const ALPN: &[u8] = b"rustify/update/1";
/// The open half of the key of the user's computer. No other one can answer under this address.
const SHARE: &str = "0000000000000000000000000000000000000000000000000000000000000000";
pub const MINE: &str = env!("CARGO_PKG_VERSION");
const PAUSE: Duration = Duration::from_secs(30 * 60);
const TRIAL: u32 = 100; // tenths of a second in which a new version must not fall over

type Problem = Box<dyn std::error::Error + Send + Sync>;

pub fn number(version: &str) -> Option<[u32; 3]> { version.trim().split('.').map(|n| n.parse().ok()).collect::<Option<Vec<u32>>>()?.try_into().ok() }

/// The newest `Rustify-1.2.3.exe` in a folder.
fn newest(folder: &Path) -> Option<(String, PathBuf)> {
    if folder.join("hold").exists() { return None; } // the user does not want to share it yet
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

fn runtime() -> tokio::runtime::Runtime { tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime") }

async fn ask(share: EndpointId, have: &str) -> Result<Option<(String, Vec<u8>)>, Problem> {
    let door = Endpoint::bind(presets::N0).await?;
    let link = door.connect(share, ALPN).await?;
    let (mut send, mut answer) = link.open_bi().await?;
    send.write_all(have.as_bytes()).await?;
    send.finish()?;
    let bytes = answer.read_to_end(200 << 20).await?;
    link.close(0u32.into(), b"");
    door.close().await;
    let Some(line) = bytes.iter().position(|b| *b == b'\n') else { return Ok(None) };
    let (version, program) = (String::from_utf8_lossy(&bytes[..line]).into_owned(), bytes[line + 1..].to_vec());
    if number(&version) <= number(have) || !program.starts_with(b"MZ") { return Err("a strange answer".into()); }
    Ok(Some((version, program)))
}

/// `--look`: asks the user's computer for a newer version. A short run of its own, so that the player does not keep the memory for it.
pub fn look(home: &Path) {
    let folder = folder(home);
    let ready = waiting(home).map(|f| f.0).unwrap_or_default();
    let have = [MINE.to_string(), ready, failed(home)].into_iter().max_by_key(|v| number(v)).unwrap();
    let share = std::env::var("RUSTIFY_SHARE").unwrap_or(SHARE.into());
    let found = runtime().block_on(async { tokio::time::timeout(Duration::from_secs(20 * 60), ask(share.parse()?, &have)).await? });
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

/// Whether the friend has the newest program in the folder `share` already: then there is nothing to share.
fn taken(folder: &Path) -> bool {
    let taken = std::fs::read_to_string(folder.join("taken.txt")).unwrap_or_default();
    newest(folder).is_none_or(|f| number(&taken) >= number(&f.0))
}

/// On the user's own computer: looks once a minute whether there is something to share.
pub fn share_new(home: PathBuf) {
    std::thread::spawn(move || loop {
        share(&home.join("share"));
        std::thread::sleep(Duration::from_secs(60));
    });
}

/// Gives the newest program in the folder `share` to the friend's copy, and ends when that copy has it.
fn share(folder: &Path) {
    if taken(folder) { return; }
    let secret = format!("{} share", name());
    let key = system::read_secret(&secret).and_then(|s| s.parse::<SecretKey>().ok()).unwrap_or_else(|| {
        let key = SecretKey::generate();
        system::keep_secret(&secret, &key.to_bytes().map(|b| format!("{b:02x}")).concat());
        key
    });
    let _ = std::fs::write(folder.join("address.txt"), key.public().to_string());
    runtime().block_on(async {
        let door = loop {
            match Endpoint::builder(presets::N0).secret_key(key.clone()).alpns(vec![ALPN.to_vec()]).bind().await {
                Ok(door) => break door,
                Err(e) => { log(&format!("share: no net: {e}")); tokio::time::sleep(Duration::from_secs(30)).await; }
            }
        };
        log("share: ready");
        while let Some(guest) = door.accept().await {
            let (folder, door) = (folder.to_path_buf(), door.clone());
            tokio::spawn(async move {
                if let Err(e) = give(guest, &folder).await { log(&format!("share: a guest was lost: {e}")); }
                if taken(&folder) { log("share: the newest version has arrived, the end"); door.close().await; }
            });
        }
    });
}

fn new_is_there(folder: &Path, have: &str) -> bool { newest(folder).is_some_and(|f| number(have) >= number(&f.0)) }

async fn give(guest: iroh::endpoint::Incoming, folder: &Path) -> Result<(), Problem> {
    let link = guest.await?;
    let (mut send, mut question) = link.accept_bi().await?;
    let have = String::from_utf8(question.read_to_end(32).await?)?;
    let new = newest(folder).filter(|f| number(&have).is_some_and(|have| number(&f.0) > Some(have)));
    log(&format!("share: {} asks, has {have:?}, gets {:?}", link.remote_id().fmt_short(), new.as_ref().map(|f| &f.0)));
    if let Some((version, file)) = new {
        send.write_all(format!("{version}\n").as_bytes()).await?;
        send.write_all(&std::fs::read(file)?).await?;
    }
    send.finish()?;
    link.closed().await; // the guest closes when it has everything
    // it counts as taken only when the guest comes again and says that it has it
    if new_is_there(folder, &have) { std::fs::write(folder.join("taken.txt"), &have)?; }
    Ok(())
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
    fn sharing_ends_when_the_newest_version_is_there() {
        let home = place("taken");
        assert!(taken(&home)); // nothing to share
        std::fs::write(home.join("Rustify-1.0.9.exe"), "MZ").unwrap();
        assert!(!taken(&home) && !new_is_there(&home, "1.0.8") && !new_is_there(&home, "rubbish") && new_is_there(&home, "1.0.9"));
        std::fs::write(home.join("taken.txt"), "1.0.9").unwrap();
        assert!(taken(&home));
        std::fs::write(home.join("Rustify-1.0.10.exe"), "MZ").unwrap();
        assert!(!taken(&home));
        std::fs::write(home.join("hold"), "").unwrap();
        assert!(taken(&home) && newest(&home).is_none());
        std::fs::remove_dir_all(home).unwrap();
    }

    /// Two ends in one computer, as they are used by `--share` and `--look`.
    #[test]
    #[ignore = "needs the net"]
    fn a_copy_gets_the_newest_version() {
        let home = place("given");
        let program = [b"MZ".to_vec(), vec![7; 3 << 20]].concat();
        std::fs::write(home.join("Rustify-900.0.0.exe"), &program).unwrap();
        runtime().block_on(async {
            let door = Endpoint::builder(presets::N0).alpns(vec![ALPN.to_vec()]).bind().await.unwrap();
            door.online().await;
            let (id, folder) = (door.id(), home.clone());
            tokio::spawn(async move { while let Some(guest) = door.accept().await { let _ = give(guest, &folder).await; } });
            assert_eq!(ask(id, "0.1.0").await.unwrap(), Some(("900.0.0".into(), program)));
            assert_eq!(ask(id, "900.0.0").await.unwrap(), None);
        });
        std::fs::remove_dir_all(home).unwrap();
    }
}
