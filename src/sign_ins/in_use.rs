use super::{Browser, Family};
use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;

const SINGLETON_LOCK: &str = "SingletonLock";
/// Chromium leaves these in its user-data folder when it is killed, as every sandbox Chromium is.
const SINGLETONS: [&str; 3] = [SINGLETON_LOCK, "SingletonSocket", "SingletonCookie"];
const PARENTLOCK: &str = ".parentlock";

/// Whether `browser` runs on the profile root `root`. A Chromium killed with its session leaves
/// `SingletonLock`, which reads as running until the Writer's end or the next Writer removes it.
pub fn browser_running(root: &Path, browser: Browser) -> io::Result<bool> {
    match browser.family() {
        Family::Chromium => match root.join(SINGLETON_LOCK).symlink_metadata() {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        },
        Family::Firefox => {
            let entries = match fs::read_dir(root) {
                Ok(entries) => entries,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
                Err(error) => return Err(error),
            };
            for entry in entries {
                let entry = entry?;
                if entry.file_type()?.is_dir() && firefox_profile_running(&entry.path())? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
}

/// Removes the `Singleton*` entries from the Chromium user-data folder `root`, without following
/// them: each is a symbolic link, and its target stays.
pub fn remove_chromium_singletons(root: &Path) -> io::Result<()> {
    for name in SINGLETONS {
        match fs::remove_file(root.join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Whether a Firefox runs on the profile folder `profile`.
pub fn firefox_profile_running(profile: &Path) -> io::Result<bool> {
    match File::open(profile.join(PARENTLOCK)) {
        Ok(file) => write_locked(&file),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Firefox holds a POSIX write lock on `.parentlock`; an open file description lock query sees it.
fn write_locked(file: &File) -> io::Result<bool> {
    let mut lock = libc::flock {
        l_type: libc::F_WRLCK as libc::c_short,
        l_whence: libc::SEEK_SET as libc::c_short,
        l_start: 0,
        l_len: 0,
        l_pid: 0,
    };
    // SAFETY: fcntl reads and fills `lock`, which outlives the call, and `file` stays open.
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_OFD_GETLK, &mut lock) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(lock.l_type != libc::F_UNLCK as libc::c_short)
}

#[cfg(test)]
pub(super) mod tests {
    use super::browser_running;
    use crate::sign_ins::Browser;
    use std::fs::{self, File};
    use std::os::fd::AsRawFd;

    pub(in crate::sign_ins) fn set_lock(file: &File, kind: libc::c_short) {
        let lock = libc::flock {
            l_type: kind,
            l_whence: libc::SEEK_SET as libc::c_short,
            l_start: 0,
            l_len: 0,
            l_pid: 0,
        };
        // SAFETY: fcntl only reads `lock`, and the descriptor stays open for the call.
        let result = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_OFD_SETLK, &lock) };
        assert_eq!(result, 0);
    }

    #[test]
    fn a_held_parentlock_or_a_singleton_lock_means_the_browser_runs() {
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().join("keek.default-release");
        fs::create_dir_all(&profile).unwrap();
        let parentlock = File::create(profile.join(".parentlock")).unwrap();
        assert!(!browser_running(root.path(), Browser::Firefox).unwrap());
        set_lock(&parentlock, libc::F_WRLCK as libc::c_short);
        assert!(browser_running(root.path(), Browser::Firefox).unwrap());
        set_lock(&parentlock, libc::F_UNLCK as libc::c_short);
        assert!(!browser_running(root.path(), Browser::Firefox).unwrap());

        let lock = root.path().join("SingletonLock");
        assert!(!browser_running(root.path(), Browser::Chromium).unwrap());
        std::os::unix::fs::symlink("keek-12", &lock).unwrap();
        assert!(browser_running(root.path(), Browser::Chromium).unwrap());
        fs::remove_file(&lock).unwrap();
        assert!(!browser_running(root.path(), Browser::Chromium).unwrap());
    }
}
