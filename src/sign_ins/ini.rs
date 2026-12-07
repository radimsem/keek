pub(super) const PROFILES_INI: &str = "profiles.ini";
/// `profiles.ini` names an install `Install<hash>`; `installs.ini` names it `<hash>`.
pub(super) const INSTALL_SECTION: &str = "Install";

pub(super) type Ini = Vec<(String, Vec<(String, String)>)>;

pub(super) fn parse(text: &str) -> Ini {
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

pub(super) fn value<'a>(keys: &'a [(String, String)], key: &str) -> Option<&'a str> {
    keys.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}
