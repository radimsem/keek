use std::{fs, io, path::Path};

pub(crate) const MIMEAPPS: &str = "mimeapps.list";

const HTTPS: &str = "x-scheme-handler/https";
const HANDLED: [&str; 3] = ["x-scheme-handler/http", HTTPS, "text/html"];
const FALLBACKS: [&str; 2] = ["chromium.desktop", "firefox.desktop"];

/// Writes the session's `mimeapps.list`, or nothing when the sandbox has no browser.
pub(crate) fn prepare_session_browser(home: &Path, session: &Path) -> io::Result<()> {
    // The sandbox mounts /usr and replaces HOME, so only apps installed here start in it.
    write(home, Path::new("/usr/share/applications"), session)
}

fn write(home: &Path, applications: &Path, session: &Path) -> io::Result<()> {
    // The developer's file is a preference, so one that can't be read falls back to the list.
    let host = fs::read_to_string(home.join(".config").join(MIMEAPPS)).unwrap_or_default();
    let browser = https_defaults(&host)
        .chain(FALLBACKS)
        .find(|name| applications.join(name).is_file());
    let Some(browser) = browser else {
        return Ok(());
    };
    let mut content = String::from("[Default Applications]\n");
    for kind in HANDLED {
        content.push_str(&format!("{kind}={browser}\n"));
    }
    fs::write(session.join(MIMEAPPS), content)
}

fn https_defaults(mimeapps: &str) -> impl Iterator<Item = &str> {
    mimeapps
        .lines()
        .skip_while(|line| line.trim() != "[Default Applications]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.strip_prefix(HTTPS)?.trim_start().strip_prefix('='))
        .flat_map(|names| names.split(';'))
        .map(str::trim)
}

#[cfg(test)]
#[path = "default_browser_tests.rs"]
mod tests;
