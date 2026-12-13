//! Startup check against the latest GitHub release, and `--self-update`.
//!
//! The startup check runs in the background while the scene plays and never blocks or
//! fails the app: any network, rate-limit or parse problem simply means "no notice".
//! weathrz builds from source, so a self-update builds the release tag with cargo and
//! swaps the result in for the running binary, wherever that is installed.

use serde::Deserialize;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::shutdown::Shutdown;

pub const RELEASES_URL: &str = "https://github.com/dilettantemode/weathrz/releases/latest";
const REPO_GIT: &str = "https://github.com/dilettantemode/weathrz";
const LATEST_API: &str = "https://api.github.com/repos/dilettantemode/weathrz/releases/latest";
const TIMEOUT: Duration = Duration::from_secs(5);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const BIN: &str = "weathrz";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

/// A newer published release than the running binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub current: String,
    pub latest: String,
    /// The release's git tag as published (`v1.2.0`), which the build checks out.
    pub tag: String,
}

impl Update {
    pub fn notice(&self) -> String {
        format!(
            "weathrz {} is available (you have {}): {}",
            self.latest, self.current, RELEASES_URL
        )
    }

    /// The command a self-update runs, for people who would rather run it themselves.
    pub fn manual_command(&self) -> String {
        format!(
            "cargo install --git {REPO_GIT} --tag {} --locked --bin {BIN}",
            self.tag
        )
    }
}

/// Asks GitHub for the latest release: `Ok(Some)` only when it is newer than this build,
/// `Ok(None)` when this build is current, `Err` when GitHub could not be asked.
pub async fn check() -> Result<Option<Update>, String> {
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .connect_timeout(CONNECT_TIMEOUT)
        .user_agent(concat!("weathrz/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(LATEST_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("cannot reach GitHub: {e}"))?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err("no weathrz release is published on GitHub yet".to_string());
    }
    let release: Release = response
        .error_for_status()
        .map_err(|e| format!("GitHub answered {e}"))?
        .json()
        .await
        .map_err(|e| format!("unexpected answer from GitHub: {e}"))?;
    Ok(newer_than(env!("CARGO_PKG_VERSION"), &release.tag_name))
}

/// Compares two versions; tags may carry a leading `v`. Pre-release and build suffixes
/// (`-rc.1`, `+meta`) are ignored, and anything unparsable counts as "not newer".
pub fn newer_than(current: &str, tag: &str) -> Option<Update> {
    let tag = tag.trim();
    let latest = tag.trim_start_matches(['v', 'V']);
    (parse(latest)? > parse(current)?).then(|| Update {
        current: current.to_string(),
        latest: latest.to_string(),
        tag: tag.to_string(),
    })
}

fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|part| part.parse::<u64>().ok());
    let major = parts.next()??;
    let minor = parts.next().unwrap_or(Some(0))?;
    let patch = parts.next().unwrap_or(Some(0))?;
    parts.next().is_none().then_some((major, minor, patch))
}

/// Asks "Update now? [y/N]" when both ends are a terminal; anything but yes is no.
/// Skipped when the app was ended by a signal, and Ctrl-C at the prompt answers no:
/// the app's signal handlers stay installed, so the read runs on its own thread and the
/// prompt watches the shutdown flag those handlers set.
pub async fn offer(shutdown: &Shutdown) -> bool {
    if shutdown.is_requested() || !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return false;
    }
    eprint!("Update now? [y/N] ");
    let _ = io::stderr().flush();
    let (send, mut answer) = tokio::sync::oneshot::channel();
    // A plain thread, not spawn_blocking: the runtime would wait for a read still
    // pending at exit, and a plain thread ends with the process.
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = send.send(io::stdin().lock().read_line(&mut line).map(|_| line));
    });
    loop {
        tokio::select! {
            line = &mut answer => return matches!(line, Ok(Ok(line)) if is_yes(&line)),
            _ = tokio::time::sleep(Duration::from_millis(100)) => {
                if shutdown.is_requested() {
                    eprintln!();
                    return false;
                }
            }
        }
    }
}

fn is_yes(answer: &str) -> bool {
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// Builds the release with cargo into a private scratch folder, then replaces the
/// running binary with it. Returns the path that was replaced.
pub fn install(update: &Update) -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|e| format!("cannot find the running weathrz: {e}"))?;
    // Fail before a build that takes minutes, not after it.
    check_writable(&exe)?;
    let scratch = private_dir()?;
    let result = build(update, &scratch).and_then(|built| replace(&built, &exe));
    let _ = std::fs::remove_dir_all(&scratch);
    result?;
    Ok(exe)
}

fn staged_path(exe: &Path) -> Result<PathBuf, String> {
    let dir = exe
        .parent()
        .ok_or_else(|| format!("{} has no parent folder", exe.display()))?;
    Ok(dir.join(format!(".{BIN}.update-{}", std::process::id())))
}

fn check_writable(exe: &Path) -> Result<(), String> {
    let probe = staged_path(exe)?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map_err(|e| format!("cannot write beside {}: {e}", exe.display()))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// A fresh build root only this user can enter. `create_dir` fails when the name
/// already exists (a planted folder or symlink), so nobody can pre-seed what is built.
fn private_dir() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!(
        "weathrz-update-{}-{:016x}",
        std::process::id(),
        rand::random::<u64>()
    ));
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .create(&dir)
        .map_err(|e| format!("cannot create a build folder {}: {e}", dir.display()))?;
    Ok(dir)
}

fn build(update: &Update, root: &Path) -> Result<PathBuf, String> {
    eprintln!("Building weathrz {} from {REPO_GIT} ...", update.latest);
    let status = Command::new("cargo")
        .args(["install", "--git", REPO_GIT, "--tag", &update.tag])
        .args(["--locked", "--force", "--bin", BIN, "--root"])
        .arg(root)
        .status()
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => {
                "cargo is not on PATH; install Rust from https://rustup.rs".to_string()
            }
            _ => format!("cannot run cargo: {e}"),
        })?;
    if !status.success() {
        return Err(format!("cargo install failed ({status})"));
    }
    let built = root
        .join("bin")
        .join(format!("{BIN}{}", std::env::consts::EXE_SUFFIX));
    built
        .is_file()
        .then_some(built)
        .ok_or_else(|| "cargo finished but left no weathrz binary".to_string())
}

/// Copies `new` beside `exe` and renames it over `exe`, so the swap is atomic and a
/// failed copy leaves the old binary untouched.
fn replace(new: &Path, exe: &Path) -> Result<(), String> {
    let staged = staged_path(exe)?;
    let fail = |what: &str, e: io::Error| {
        let _ = std::fs::remove_file(&staged);
        format!("cannot {what} {}: {e}", exe.display())
    };
    std::fs::copy(new, &staged).map_err(|e| fail("stage the new binary beside", e))?;
    if let Ok(meta) = std::fs::metadata(exe) {
        let _ = std::fs::set_permissions(&staged, meta.permissions());
    }
    // Windows will not rename over a running executable, but it will move it aside;
    // put it back if the swap then fails, so weathrz is never left missing.
    if cfg!(windows) {
        let old = exe.with_extension("old.exe");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(exe, &old).map_err(|e| fail("move aside", e))?;
        if let Err(e) = std::fs::rename(&staged, exe) {
            let _ = std::fs::rename(&old, exe);
            return Err(fail("replace", e));
        }
        return Ok(());
    }
    std::fs::rename(&staged, exe).map_err(|e| fail("replace", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_release_is_reported() {
        let update = newer_than("1.0.0", "v1.0.1").unwrap();
        assert_eq!(update.latest, "1.0.1");
        assert_eq!(update.current, "1.0.0");
        assert_eq!(update.tag, "v1.0.1");
        assert!(newer_than("1.0.0", "1.1.0").is_some());
        assert!(newer_than("1.9.9", "v2.0.0").is_some());
    }

    #[test]
    fn numbers_compare_numerically_not_as_text() {
        assert!(newer_than("1.9.0", "v1.10.0").is_some());
        assert!(newer_than("1.10.0", "v1.9.0").is_none());
    }

    #[test]
    fn same_or_older_release_is_quiet() {
        assert!(newer_than("1.0.0", "v1.0.0").is_none());
        assert!(newer_than("1.2.0", "v1.1.9").is_none());
    }

    #[test]
    fn short_and_suffixed_tags_parse() {
        assert!(newer_than("1.0.0", "v2").is_some());
        assert!(newer_than("1.0.0", "v1.1").is_some());
        assert!(newer_than("1.0.0", "v1.0.1-rc.1").is_some());
        assert!(newer_than("1.0.0", "1.0.0+build.5").is_none());
    }

    #[test]
    fn garbage_tags_are_quiet() {
        assert!(newer_than("1.0.0", "nightly").is_none());
        assert!(newer_than("1.0.0", "").is_none());
        assert!(newer_than("1.0.0", "v1.0.0.1").is_none());
        assert!(newer_than("1.0.0", "v1.x.0").is_none());
    }

    #[test]
    fn notice_and_command_name_the_release() {
        let update = newer_than("1.0.0", "v1.2.0").unwrap();
        let notice = update.notice();
        assert!(notice.contains("1.2.0") && notice.contains("1.0.0"));
        assert!(notice.contains(RELEASES_URL));
        assert!(update.manual_command().contains("--tag v1.2.0"));
    }

    #[test]
    fn only_yes_means_yes() {
        for yes in ["y", "Y", "yes", " YES \n"] {
            assert!(is_yes(yes), "{yes:?}");
        }
        for no in ["", "\n", "n", "no", "yep", "sure"] {
            assert!(!is_yes(no), "{no:?}");
        }
    }

    #[test]
    fn build_folder_is_fresh_and_private() {
        let dir = private_dir().unwrap();
        let other = private_dir().unwrap();
        assert_ne!(dir, other);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        std::fs::remove_dir(&dir).unwrap();
        std::fs::remove_dir(&other).unwrap();
    }

    #[test]
    fn writable_check_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("weathrz-probe-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("weathrz");
        std::fs::write(&exe, "x").unwrap();
        check_writable(&exe).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replace_swaps_the_binary_and_keeps_its_mode() {
        let dir = std::env::temp_dir().join(format!("weathrz-replace-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("weathrz");
        let new = dir.join("built");
        std::fs::write(&exe, "old").unwrap();
        std::fs::write(&new, "new").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        replace(&new, &exe).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&exe).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
        }
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with('.'))
            .collect();
        assert!(leftovers.is_empty(), "staged file left behind");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
