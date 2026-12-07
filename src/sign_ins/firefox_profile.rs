use super::ini::{self, INSTALL_SECTION, PROFILES_INI};
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

const KEEK_PROFILE: &str = "keek.default-release";
const INSTALLS_INI: &str = "installs.ini";

/// The profile folder Firefox opens from `root`: the install default, else the profile marked
/// `Default=1`, else the first. Without a `profiles.ini`, makes `keek.default-release` the
/// default of every install in `install_sections`.
pub(super) fn profile_for_writing(root: &Path, install_sections: &[String]) -> io::Result<PathBuf> {
    match fs::read_to_string(root.join(PROFILES_INI)) {
        Ok(text) => match chosen(root, &ini::parse(&text)) {
            Some(profile) => Ok(profile),
            None => create(root, install_sections),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => create(root, install_sections),
        Err(error) => Err(error),
    }
}

fn chosen(root: &Path, sections: &ini::Ini) -> Option<PathBuf> {
    let install_default = sections
        .iter()
        .filter(|(section, _)| section.starts_with(INSTALL_SECTION))
        .find_map(|(_, keys)| ini::value(keys, "Default"))
        .map(|path| root.join(path));
    let profiles: Vec<_> = sections
        .iter()
        .filter(|(section, _)| section.starts_with("Profile"))
        .map(|(_, keys)| keys)
        .collect();
    let marked = profiles
        .iter()
        .find(|keys| ini::value(keys, "Default") == Some("1"))
        .or(profiles.first());
    install_default.or_else(|| {
        let keys = marked?;
        let path = ini::value(keys, "Path")?;
        Some(match ini::value(keys, "IsRelative") {
            Some("0") => PathBuf::from(path),
            _ => root.join(path),
        })
    })
}

fn create(root: &Path, install_sections: &[String]) -> io::Result<PathBuf> {
    let profile = root.join(KEEK_PROFILE);
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&profile)?;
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
    fs::write(root.join(PROFILES_INI), profiles)?;
    fs::write(root.join(INSTALLS_INI), installs)?;
    Ok(profile)
}
