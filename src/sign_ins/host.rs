use super::{Browser, chromium, firefox};
use crate::default_browser::{MIMEAPPS, https_defaults};
use std::fs;
use std::path::{Path, PathBuf};

const BROWSERS: [Browser; 5] = [
    Browser::Chromium,
    Browser::Chrome,
    Browser::Brave,
    Browser::Edge,
    Browser::Firefox,
];
const LOCAL_STATE: &str = "Local State";
const PROFILES_INI: &str = "profiles.ini";
const INSTALL_SECTION: &str = "Install";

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
    for ini in firefox_inis(home) {
        for (section, _) in ini {
            if section.starts_with(INSTALL_SECTION) && !sections.contains(&section) {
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
        for (_, keys) in parse_ini(&text) {
            let (Some(name), Some(path)) = (value(&keys, "Name"), value(&keys, "Path")) else {
                continue;
            };
            let folder = match value(&keys, "IsRelative") {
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

type Ini = Vec<(String, Vec<(String, String)>)>;

fn firefox_inis(home: &Path) -> impl Iterator<Item = Ini> {
    Browser::Firefox
        .config_roots()
        .iter()
        .filter_map(move |root| fs::read_to_string(home.join(root).join(PROFILES_INI)).ok())
        .map(|text| parse_ini(&text))
}

fn parse_ini(text: &str) -> Ini {
    let mut sections: Ini = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(section) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            sections.push((section.to_owned(), Vec::new()));
        } else if let (Some((key, value)), Some((_, keys))) =
            (line.split_once('='), sections.last_mut())
        {
            keys.push((key.trim().to_owned(), value.trim().to_owned()));
        }
    }
    sections
}

fn value<'a>(keys: &'a [(String, String)], key: &str) -> Option<&'a str> {
    keys.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}
