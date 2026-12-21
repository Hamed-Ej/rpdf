//! Windows release updates. Only the fixed upstream repository can supply
//! release metadata. Never follow a download URL supplied by the metadata.
use anyhow::{Context, Result, ensure};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;
use std::process::{Command, Stdio};

const LATEST: &str = "https://api.github.com/repos/Hamed-Ej/rpdf/releases/latest";
const MAX_METADATA: u64 = 2 * 1024 * 1024;
const MAX_BINARY: u64 = 256 * 1024 * 1024;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const AUTOMATIC: bool = cfg!(all(
    windows,
    target_arch = "x86_64",
    not(debug_assertions),
    not(feature = "visual-tests")
));

#[derive(Debug, Default)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Version),
    Installed(Version),
    Failed,
}

impl Status {
    pub fn label(&self) -> String {
        match self {
            Self::Idle if AUTOMATIC => "Automatic updates on".into(),
            Self::Idle => "Development build · check only".into(),
            Self::Checking => "Checking for updates…".into(),
            Self::Current => "Up to date".into(),
            Self::Available(v) => format!("v{v} available · check only"),
            Self::Installed(v) => format!("v{v} installed · reopen to use"),
            Self::Failed => "Update failed · try again".into(),
        }
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

struct Update {
    version: Version,
    size: u64,
    hash: [u8; 32],
}

fn select(release: Release, current: &Version) -> Result<Option<Update>> {
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .context("missing version prefix")?,
    )?;
    if !version.pre.is_empty() || !version.build.is_empty() || version <= *current {
        return Ok(None);
    }
    let asset = release
        .assets
        .into_iter()
        .find(|a| a.name == "rpdf.exe")
        .context("missing Windows executable")?;
    ensure!(
        (1..=MAX_BINARY).contains(&asset.size),
        "unexpected executable size"
    );
    let digest = asset
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .context("missing SHA-256 digest")?;
    ensure!(digest.len() == 64 && digest.is_ascii(), "invalid digest");
    let mut hash = [0; 32];
    for (i, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&digest[2 * i..2 * i + 2], 16)?;
    }
    Ok(Some(Update {
        version,
        size: asset.size,
        hash,
    }))
}

// Use Windows' HTTPS client without invoking a shell or loading a user curlrc.
fn fetch(url: &str, limit: u64, output: &mut File) -> Result<()> {
    let root = std::env::var_os("SystemRoot").context("Windows system folder unavailable")?;
    let mut command = Command::new(Path::new(&root).join("System32/curl.exe"));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let result = command
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--location",
            "--max-redirs",
            "4",
            "--connect-timeout",
            "10",
            "--max-time",
            "180",
            "--max-filesize",
        ])
        .arg(limit.to_string())
        .args([
            "--user-agent",
            concat!("rpdf/", env!("CARGO_PKG_VERSION")),
            url,
        ])
        .stdin(Stdio::null())
        .stdout(output.try_clone()?)
        .stderr(Stdio::piped())
        .output()?;
    ensure!(
        result.status.success(),
        "download failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    ensure!(output.metadata()?.len() <= limit, "oversize download");
    output.rewind()?;
    Ok(())
}

fn verify(mut file: impl Read, update: &Update) -> Result<()> {
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    let mut size = 0;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        ensure!(size <= update.size, "oversize executable");
        hash.update(&buffer[..n]);
    }
    ensure!(
        size == update.size && hash.finalize()[..] == update.hash,
        "update verification failed"
    );
    Ok(())
}

fn download(update: &Update, file: &mut File) -> Result<()> {
    let url = format!(
        "https://github.com/Hamed-Ej/rpdf/releases/download/v{}/rpdf.exe",
        update.version
    );
    fetch(&url, update.size, file)
}

fn latest(current: &Version) -> Result<Option<Update>> {
    let mut metadata = tempfile::tempfile()?;
    fetch(LATEST, MAX_METADATA, &mut metadata)?;
    let release = serde_json::from_reader(metadata)?;
    select(release, current)
}

pub fn check() -> Result<Status> {
    let Some(update) = latest(&Version::parse(VERSION)?)? else {
        return Ok(Status::Current);
    };
    if !AUTOMATIC {
        return Ok(Status::Available(update.version));
    }
    #[cfg(windows)]
    install(&std::env::current_exe()?, &update, |file| {
        download(&update, file)
    })?;
    Ok(Status::Installed(update.version))
}

#[cfg(windows)]
fn install(
    target: &Path,
    update: &Update,
    fetch_binary: impl FnOnce(&mut File) -> Result<()>,
) -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_DELETE;

    // Stage on the same volume. Deny writers throughout verification and
    // publication but allow the verified file to be renamed while still open.
    let dir = tempfile::tempdir_in(target.parent().context("missing app folder")?)?;
    let path = dir.path().join("rpdf.tmp");
    let mut staged = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(FILE_SHARE_DELETE)
        .open(&path)?;
    let original = target.metadata()?;
    fetch_binary(&mut staged)?;
    staged.sync_all()?;
    staged.rewind()?;
    verify(&mut staged, update)?;
    let now = target.metadata()?;
    ensure!(
        original.modified()? == now.modified()? && original.len() == now.len(),
        "another instance updated rpdf"
    );
    publish(target, &path)
}

// Windows lets a mapped executable move but refuses to overwrite it.
// Keep one previous version in the app directory for recovery.
#[cfg(windows)]
fn publish(target: &Path, staged: &Path) -> Result<()> {
    let mut previous = target.as_os_str().to_owned();
    previous.push(".rpdf-previous");
    std::fs::rename(target, &previous).context("could not move the running version")?;
    if let Err(error) = std::fs::rename(staged, target) {
        std::fs::rename(&previous, target).context("could not restore previous version")?;
        return Err(error).context("could not publish verified version");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Release {
        Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
            assets: vec![Asset {
                name: "rpdf.exe".into(),
                size: 3,
                digest: Some(
                    "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
                        .into(),
                ),
            }],
        }
    }

    #[test]
    fn accepts_only_newer_stable_releases() {
        let current = Version::new(0, 0, 9);
        for tag in ["v0.0.8", "v0.0.9", "v0.1.0-beta.1", "v0.1.0+build"] {
            assert!(select(release(tag), &current).unwrap().is_none());
        }
        assert!(select(release("v0.0.10"), &current).unwrap().is_some());
        let mut draft = release("v1.0.0");
        draft.draft = true;
        assert!(select(draft, &current).unwrap().is_none());
        let mut missing = release("v1.0.0");
        missing.assets[0].digest = None;
        assert!(select(missing, &current).is_err());
        assert!(select(release("v1.0.0/other"), &current).is_err());
    }

    #[test]
    fn rejects_incomplete_or_modified_downloads() {
        let update = select(release("v1.0.0"), &Version::new(0, 0, 1))
            .unwrap()
            .unwrap();
        verify(&b"abc"[..], &update).unwrap();
        for bad in ["ab", "abd", "abcd"] {
            assert!(verify(bad.as_bytes(), &update).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    fn verified_install_keeps_open_handles_and_preserves_original_on_failure() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test reader.exe");
        std::fs::write(&path, b"old").unwrap();
        assert!(publish(&path, &dir.path().join("missing")).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        let mut running = File::open(&path).unwrap();
        let update = select(release("v1.0.0"), &Version::new(0, 0, 1))
            .unwrap()
            .unwrap();
        assert!(install(&path, &update, |f| Ok(f.write_all(b"bad")?)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"old");
        install(&path, &update, |f| Ok(f.write_all(b"abc")?)).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"abc");
        let mut old = String::new();
        running.read_to_string(&mut old).unwrap();
        assert_eq!(old, "old");
    }

    #[test]
    #[cfg(windows)]
    #[ignore = "compiles and launches a disposable Windows test fixture"]
    fn replaces_running_executable() -> Result<()> {
        use std::io::Write;
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("fixture.rs");
        let exe = dir.path().join("reader fixture.exe");
        std::fs::write(
            &source,
            "fn main() { std::io::stdin().read_line(&mut String::new()).unwrap(); }",
        )?;
        ensure!(
            Command::new("rustc")
                .arg(&source)
                .arg("-o")
                .arg(&exe)
                .status()?
                .success()
        );
        let mut child = Command::new(&exe).stdin(Stdio::piped()).spawn()?;
        let update = select(release("v1.0.0"), &Version::new(0, 0, 1))?.unwrap();
        let result = install(&exe, &update, |file| Ok(file.write_all(b"abc")?));
        assert!(child.try_wait()?.is_none());
        drop(child.stdin.take());
        ensure!(child.wait()?.success());
        result?;
        assert_eq!(std::fs::read(exe)?, b"abc");
        Ok(())
    }

    #[test]
    #[ignore = "downloads the current public release without executing it"]
    fn live_release_download() -> Result<()> {
        let update = latest(&Version::new(0, 0, 0))?.context("no release")?;
        let mut file = tempfile::tempfile()?;
        download(&update, &mut file)?;
        verify(file, &update)
    }
}
