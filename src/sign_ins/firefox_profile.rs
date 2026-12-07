use super::firefox::{FirefoxError, refuse_found_link};
use super::ini::{self, INSTALL_SECTION, PROFILES_INI};
use super::links::first_link;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

const KEEK_PROFILE: &str = "keek.default-release";
const INSTALLS_INI: &str = "installs.ini";

/// The profile folder Firefox opens from `root`, relative to it: the install default, else the
/// profile marked `Default=1`, else the first. `None` when there is no `profiles.ini` or it names
/// no profile. A sandbox session can rewrite this `profiles.ini`, so a profile outside `root` is
/// refused.
pub(super) fn chosen_profile(root: &Path) -> Result<Option<PathBuf>, FirefoxError> {
    refuse_link(root, Path::new(PROFILES_INI))?;
    let text = match fs::read_to_string(root.join(PROFILES_INI)) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(FirefoxError::Profile {
                path: root.to_owned(),
                source,
            });
        }
    };
    let sections = ini::parse(&text);
    let install_default = sections
        .iter()
        .filter(|(section, _)| section.starts_with(INSTALL_SECTION))
        .find_map(|(_, keys)| ini::value(keys, "Default"));
    if let Some(path) = install_default {
        return inside(root, path).map(Some);
    }
    let profiles: Vec<_> = sections
        .iter()
        .filter(|(section, _)| section.starts_with("Profile"))
        .map(|(_, keys)| keys)
        .collect();
    let Some(keys) = profiles
        .iter()
        .find(|keys| ini::value(keys, "Default") == Some("1"))
        .or(profiles.first())
    else {
        return Ok(None);
    };
    let Some(path) = ini::value(keys, "Path") else {
        return Ok(None);
    };
    match ini::value(keys, "IsRelative") {
        Some("0") => Err(FirefoxError::ProfileOutside {
            path: path.to_owned(),
        }),
        _ => inside(root, path).map(Some),
    }
}

/// The profile to write into, relative to `root`: the chosen one, or `keek.default-release`,
/// made the default of every install in `install_sections` when there is none.
pub(super) fn profile_for_writing(
    root: &Path,
    install_sections: &[String],
) -> Result<PathBuf, FirefoxError> {
    match chosen_profile(root)? {
        Some(profile) => Ok(profile),
        None => create(root, install_sections),
    }
}

fn inside(root: &Path, path: &str) -> Result<PathBuf, FirefoxError> {
    let relative = PathBuf::from(path);
    let mut components = relative.components().peekable();
    if components.peek().is_none()
        || !components.all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(FirefoxError::ProfileOutside {
            path: path.to_owned(),
        });
    }
    refuse_link(root, &relative)?;
    Ok(relative)
}

fn refuse_link(root: &Path, relative: &Path) -> Result<(), FirefoxError> {
    refuse_found_link(root, relative, first_link(root, relative))
}

fn create(root: &Path, install_sections: &[String]) -> Result<PathBuf, FirefoxError> {
    refuse_link(root, Path::new(INSTALLS_INI))?;
    refuse_link(root, Path::new(KEEK_PROFILE))?;
    let mut profiles = format!(
        "[General]\nStartWithLastProfile=1\nVersion=2\n\n\
         [Profile0]\nName=default-release\nIsRelative=1\nPath={KEEK_PROFILE}\nDefault=1\n"
    );
    let mut installs = String::new();
    for section in install_sections {
        let locked = format!("Default={KEEK_PROFILE}\nLocked=1\n");
        profiles.push_str(&format!("\n[{section}]\n{locked}"));
        let hash = section.strip_prefix(INSTALL_SECTION).unwrap_or(section);
        installs.push_str(&format!("[{hash}]\n{locked}\n"));
    }
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(root.join(KEEK_PROFILE))
        .and_then(|()| write_without_following(&root.join(PROFILES_INI), &profiles))
        .and_then(|()| write_without_following(&root.join(INSTALLS_INI), &installs))
        .map_err(|source| FirefoxError::Profile {
            path: root.to_owned(),
            source,
        })?;
    Ok(PathBuf::from(KEEK_PROFILE))
}

/// Writes `text` to `path`, failing on a symbolic link planted there since the check.
fn write_without_following(path: &Path, text: &str) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?
        .write_all(text.as_bytes())
}
