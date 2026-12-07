use std::fmt;
use std::path::{Component, Path};

pub const KEEK_HOME_PATHS: &[&str] = &[
    ".cache/keek",
    ".cua-driver",
    ".config/hypr",
    ".config/omarchy",
    ".config/mimeapps.list",
    ".local/state/omarchy",
    ".config/chromium-flags.conf",
    ".config/chrome-flags.conf",
    ".config/brave-flags.conf",
    ".config/microsoft-edge-stable-flags.conf",
];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PersistPath(String);

impl PersistPath {
    pub fn parse(raw: &str) -> Result<Self, String> {
        if raw.contains('\0') {
            return Err("persist path contains a NUL byte. Remove it".into());
        }

        let mut parts = Vec::new();
        for component in Path::new(raw).components() {
            match component {
                Component::RootDir | Component::Prefix(_) => {
                    return Err(format!(
                        "persist path {raw:?} is absolute. Give it relative to HOME, such as \".config/chromium\""
                    ));
                }
                Component::CurDir => {}
                Component::ParentDir => {
                    if parts.pop().is_none() {
                        return Err(format!(
                            "persist path {raw:?} leaves HOME. Remove the \"..\" that climbs out of it"
                        ));
                    }
                }
                Component::Normal(part) => parts.push(part.to_string_lossy()),
            }
        }

        let path = parts.join("/");
        match path.as_str() {
            "" => Err(format!(
                "persist path {raw:?} names HOME itself. Name a folder inside it, such as \".config/chromium\""
            )),
            ".cache" => Err(format!(
                "persist path {raw:?} is the cache folder, which every session starts without. Name a folder inside it or elsewhere"
            )),
            _ => Ok(Self(path)),
        }
    }

    pub fn as_path(&self) -> &Path {
        Path::new(&self.0)
    }
}

impl fmt::Display for PersistPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

pub fn problem(paths: &[String]) -> Option<String> {
    let mut normalised: Vec<PersistPath> = Vec::new();
    for raw in paths {
        let path = match PersistPath::parse(raw) {
            Ok(path) => path,
            Err(error) => return Some(error),
        };
        for &keek in KEEK_HOME_PATHS {
            if path.as_path().starts_with(keek) || Path::new(keek).starts_with(path.as_path()) {
                return Some(format!(
                    "persist path {raw:?} covers {keek:?}, which keek sets up in every session. Name a folder beside it"
                ));
            }
        }
        for earlier in &normalised {
            let (inner, outer) = if path.as_path().starts_with(earlier.as_path()) {
                (&path.0, &earlier.0)
            } else if earlier.as_path().starts_with(path.as_path()) {
                (&earlier.0, &path.0)
            } else {
                continue;
            };
            return Some(format!(
                "persist path {inner:?} sits inside persist path {outer:?}. Keep only {outer:?}"
            ));
        }
        normalised.push(path);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{PersistPath, problem};

    #[test]
    fn persist_paths_are_normalised_relative_paths_inside_home() {
        assert_eq!(
            PersistPath::parse(".config/./chromium")
                .unwrap()
                .to_string(),
            ".config/chromium"
        );
        assert_eq!(
            PersistPath::parse(".config/x/../Claude/")
                .unwrap()
                .to_string(),
            ".config/Claude"
        );
        assert_eq!(
            PersistPath::parse(".cache/ms-playwright")
                .unwrap()
                .to_string(),
            ".cache/ms-playwright"
        );
    }

    #[test]
    fn a_persist_path_that_leaves_home_or_names_cache_is_refused_with_the_path() {
        for (raw, words) in [
            ("/etc", "is absolute"),
            ("../x", "leaves HOME"),
            (".config/../../x", "leaves HOME"),
            (".", "names HOME itself"),
            ("", "names HOME itself"),
            (".cache", "cache folder"),
        ] {
            let error = PersistPath::parse(raw).unwrap_err();
            assert!(
                error.contains(&format!("{raw:?}")) && error.contains(words),
                "{error}"
            );
        }
    }

    #[test]
    fn persist_refuses_paths_over_keeks_own_session_files() {
        for raw in [
            ".config",
            ".config/hypr",
            ".config/hypr/x",
            ".local",
            ".local/state/omarchy",
            ".config/chromium-flags.conf",
            ".cache/keek",
            ".cache/keek/sessions",
            ".cua-driver",
        ] {
            let error = problem(&[raw.into()]).unwrap();
            assert!(
                error.contains(&format!("{raw:?}")) && error.contains("keek sets up"),
                "{error}"
            );
        }
        assert_eq!(
            problem(&[
                ".local/share/keyrings".into(),
                ".config/Claude".into(),
                ".cache/ms-playwright".into()
            ]),
            None
        );
    }

    #[test]
    fn persist_refuses_one_path_inside_another() {
        let error = problem(&[
            ".config/chromium".into(),
            ".config/./chromium/Default".into(),
        ])
        .unwrap();
        assert!(
            error.contains("\".config/chromium/Default\"")
                && error.contains("\".config/chromium\""),
            "{error}"
        );
    }
}
