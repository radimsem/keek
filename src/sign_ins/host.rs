use super::ini::{self, Ini, PROFILES_INI};
use super::{Browser, chromium, firefox};
use crate::default_browser::{MIMEAPPS, https_defaults};
use std::fs;
use std::path::{Path, PathBuf};

pub(super) const BROWSERS: [Browser; 5] = [
    Browser::Chromium,
    Browser::Chrome,
    Browser::Brave,
    Browser::Edge,
    Browser::Firefox,
];
const LOCAL_STATE: &str = "Local State";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostProfile {
    pub browser: Browser,
    pub name: String,
    pub folder: PathBuf,
    pub default: bool,
}

/// The host's browser profiles that hold a cookie store, the default browser's first.
pub fn host_profiles(home: &Path) -> Vec<HostProfile> {
    let default = default_browser(home);
    let mut profiles: Vec<HostProfile> = BROWSERS
        .into_iter()
        .flat_map(|browser| {
            let found = match browser.family() {
                super::Family::Chromium => chromium_profiles(home, browser),
                super::Family::Firefox => firefox_profiles(home),
            };
            found.into_iter().map(move |(name, folder)| HostProfile {
                browser,
                name,
                folder,
                default: Some(browser) == default,
            })
        })
        .collect();
    profiles.sort_by_key(|profile| !profile.default);
    profiles
}

pub fn firefox_install_sections(home: &Path) -> Vec<String> {
    let mut sections = Vec::new();
    for file in firefox_inis(home) {
        for (section, _) in file {
            if section.starts_with(ini::INSTALL_SECTION) && !sections.contains(&section) {
                sections.push(section);
            }
        }
    }
    sections
}

fn default_browser(home: &Path) -> Option<Browser> {
    let mimeapps = fs::read_to_string(home.join(".config").join(MIMEAPPS)).ok()?;
    https_defaults(&mimeapps).find_map(Browser::from_desktop_id)
}

fn chromium_profiles(home: &Path, browser: Browser) -> Vec<(String, PathBuf)> {
    let mut profiles = Vec::new();
    for root in browser.config_roots() {
        let root = home.join(root);
        let local_state = fs::read_to_string(root.join(LOCAL_STATE))
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        let mut folders: Vec<PathBuf> = entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|folder| chromium::store_in(folder).is_some())
            .collect();
        folders.sort();
        for folder in folders {
            let dir = folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let name = local_state
                .as_ref()
                .and_then(|state| {
                    state
                        .get("profile")?
                        .get("info_cache")?
                        .get(&dir)?
                        .get("name")?
                        .as_str()
                })
                .map_or(dir, str::to_owned);
            profiles.push((name, folder));
        }
    }
    profiles
}

fn firefox_profiles(home: &Path) -> Vec<(String, PathBuf)> {
    let mut profiles = Vec::new();
    for root in Browser::Firefox.config_roots() {
        let root = home.join(root);
        let Ok(text) = fs::read_to_string(root.join(PROFILES_INI)) else {
            continue;
        };
        for (_, keys) in ini::parse(&text) {
            let (Some(name), Some(path)) = (ini::value(&keys, "Name"), ini::value(&keys, "Path"))
            else {
                continue;
            };
            let folder = match ini::value(&keys, "IsRelative") {
                Some("0") => PathBuf::from(path),
                _ => root.join(path),
            };
            if folder.join(firefox::STORE).is_file() {
                profiles.push((name.to_owned(), folder));
            }
        }
    }
    profiles
}

fn firefox_inis(home: &Path) -> impl Iterator<Item = Ini> {
    Browser::Firefox
        .config_roots()
        .iter()
        .filter_map(move |root| fs::read_to_string(home.join(root).join(PROFILES_INI)).ok())
        .map(|text| ini::parse(&text))
}
