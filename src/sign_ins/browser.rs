use crate::project::PersistPath;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Browser {
    Chromium,
    Chrome,
    Brave,
    Edge,
    Firefox,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Chromium,
    Firefox,
}

impl Browser {
    pub fn name(self) -> &'static str {
        match self {
            Self::Chromium => "Chromium",
            Self::Chrome => "Chrome",
            Self::Brave => "Brave",
            Self::Edge => "Edge",
            Self::Firefox => "Firefox",
        }
    }

    pub fn family(self) -> Family {
        match self {
            Self::Chromium | Self::Chrome | Self::Brave | Self::Edge => Family::Chromium,
            Self::Firefox => Family::Firefox,
        }
    }

    pub fn from_desktop_id(id: &str) -> Option<Self> {
        match id {
            "chromium.desktop" => Some(Self::Chromium),
            "google-chrome.desktop" => Some(Self::Chrome),
            "brave-browser.desktop" => Some(Self::Brave),
            "microsoft-edge.desktop" => Some(Self::Edge),
            "firefox.desktop" => Some(Self::Firefox),
            _ => None,
        }
    }

    pub fn config_roots(self) -> &'static [&'static str] {
        match self {
            Self::Chromium => &[".config/chromium"],
            Self::Chrome => &[".config/google-chrome"],
            Self::Brave => &[".config/BraveSoftware/Brave-Browser"],
            Self::Edge => &[".config/microsoft-edge"],
            Self::Firefox => &[".mozilla/firefox", ".config/mozilla/firefox"],
        }
    }

    pub fn flags_file(self) -> Option<&'static str> {
        match self {
            Self::Chromium => Some(".config/chromium-flags.conf"),
            Self::Chrome => Some(".config/chrome-flags.conf"),
            Self::Brave => Some(".config/brave-flags.conf"),
            Self::Edge => Some(".config/microsoft-edge-stable-flags.conf"),
            Self::Firefox => None,
        }
    }

    pub fn keyring_application(self) -> Option<&'static str> {
        match self {
            Self::Chromium => Some("chromium"),
            Self::Chrome => Some("chrome"),
            Self::Brave => Some("brave"),
            Self::Edge => Some("microsoft-edge"),
            Self::Firefox => None,
        }
    }

    pub fn kept_root(self, persist: &[PersistPath]) -> Option<PersistPath> {
        self.config_roots().iter().find_map(|root| {
            persist
                .iter()
                .find(|path| path.as_path() == Path::new(root))
                .cloned()
        })
    }

    pub fn suggested_root(self) -> &'static str {
        match self {
            Self::Chromium => ".config/chromium",
            Self::Chrome => ".config/google-chrome",
            Self::Brave => ".config/BraveSoftware/Brave-Browser",
            Self::Edge => ".config/microsoft-edge",
            Self::Firefox => ".config/mozilla/firefox",
        }
    }
}

pub fn session_browser(home: &Path) -> Option<Browser> {
    Browser::from_desktop_id(&crate::default_browser::session_browser_id(home)?)
}
