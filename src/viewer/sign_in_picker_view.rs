use crate::sign_ins::Domain;
use crate::sign_ins::cookie::{DomainSummary, last_use_words};
use crate::sign_ins::host::HostProfile;
use crate::sign_ins::import::{ImportContext, Imported};
use crate::sign_ins::words::list;
use chrono::{DateTime, Utc};
use std::collections::BTreeSet;

const TITLE: &str = "Import sign-in";
const DESCRIPTION: &str =
    "Copies cookies for the domains you pick into this Project's saved sign-ins.";
const FOOTNOTE: &str = "Only picked domains are copied, into a folder only you can read. keek deletes saved sign-ins that go unused for 30 days. The Verification Video may show the signed-in account.";
const DEFAULT_TAG: &str = "Omarchy default";
const LOADING: &str = "Reading the cookie store.";
const NO_PROFILES: &str = "keek found no browser profile with cookies on this computer. Sign in to a site in Chromium, Chrome, Brave, Edge, or Firefox, then open Import sign-in again.";
const NO_COOKIES: &str = "This profile has no cookies.";

/// A host profile's domains, read once when the picker opens.
#[derive(Debug, PartialEq, Eq)]
pub enum ProfileList {
    Loading,
    Loaded(Vec<DomainSummary>),
    Failed(String),
}

#[derive(Debug)]
pub struct PickerState {
    pub project: String,
    pub context: ImportContext,
    pub profiles: Vec<HostProfile>,
    /// One per profile, in the same order.
    pub lists: Vec<ProfileList>,
    pub selected: usize,
    /// Kept across browsers; only the selected profile's domains count and import.
    pub picked: BTreeSet<Domain>,
    pub filter: String,
    pub blocked: Option<String>,
    pub outcome: Option<Result<String, String>>,
}

impl PickerState {
    /// `profiles` come from `host_profiles`, which puts the default browser first.
    pub fn new(project: String, context: ImportContext, profiles: Vec<HostProfile>) -> Self {
        Self {
            project,
            context,
            lists: profiles.iter().map(|_| ProfileList::Loading).collect(),
            profiles,
            selected: 0,
            picked: BTreeSet::new(),
            filter: String::new(),
            blocked: None,
            outcome: None,
        }
    }

    pub fn toggle(&mut self, domain: &Domain) {
        if !self.picked.remove(domain) {
            self.picked.insert(domain.clone());
        }
    }

    pub fn selected_domains(&self) -> &[DomainSummary] {
        match self.lists.get(self.selected) {
            Some(ProfileList::Loaded(domains)) => domains,
            Some(ProfileList::Loading | ProfileList::Failed(_)) | None => &[],
        }
    }

    pub fn picked_here(&self) -> BTreeSet<Domain> {
        self.selected_domains()
            .iter()
            .filter(|summary| self.picked.contains(&summary.domain))
            .map(|summary| summary.domain.clone())
            .collect()
    }

    pub fn imported(&self) -> bool {
        matches!(self.outcome, Some(Ok(_)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FootnoteTone {
    Plain,
    Imported,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserRow {
    pub name: &'static str,
    pub profile: String,
    pub tag: Option<&'static str>,
    pub count: String,
    pub selected: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DomainRow {
    pub domain: Domain,
    pub host: String,
    pub detail: String,
    pub picked: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct PickerView {
    pub title: &'static str,
    pub subtitle: String,
    pub description: String,
    pub browsers: Vec<BrowserRow>,
    pub domains_label: &'static str,
    pub picked_label: String,
    pub rows: Vec<DomainRow>,
    /// Shown in place of the rows while they load, when they failed, or when none match.
    pub list_note: Option<String>,
    pub footnote: String,
    pub footnote_tone: FootnoteTone,
    pub cta: String,
    pub cta_enabled: bool,
    pub cta_reason: Option<String>,
}

pub fn view(state: &PickerState, now: DateTime<Utc>) -> PickerView {
    let next = match state.context {
        ImportContext::Session => "This session and later ones start signed in.",
        ImportContext::Cli => "Its next session starts signed in.",
    };
    let browsers = state
        .profiles
        .iter()
        .zip(&state.lists)
        .enumerate()
        .map(|(index, (profile, list))| BrowserRow {
            name: profile.browser.name(),
            profile: profile.name.clone(),
            tag: profile.default.then_some(DEFAULT_TAG),
            count: match list {
                ProfileList::Loaded(domains) => plural(domains.len(), "domain"),
                ProfileList::Loading | ProfileList::Failed(_) => String::new(),
            },
            selected: index == state.selected,
        })
        .collect();
    let filter = state.filter.trim().to_lowercase();
    let rows: Vec<DomainRow> = state
        .selected_domains()
        .iter()
        .filter(|summary| summary.domain.as_str().contains(&filter))
        .map(|summary| DomainRow {
            domain: summary.domain.clone(),
            host: summary.domain.to_string(),
            detail: format!(
                "{} · {}",
                plural(summary.cookies, "cookie"),
                last_use_words(now, summary.last_used)
            ),
            picked: state.picked.contains(&summary.domain),
        })
        .collect();
    let list_note = match state.lists.get(state.selected) {
        None => Some(NO_PROFILES.to_owned()),
        Some(ProfileList::Loading) => Some(LOADING.to_owned()),
        Some(ProfileList::Failed(message)) => Some(message.clone()),
        Some(ProfileList::Loaded(domains)) if domains.is_empty() => Some(NO_COOKIES.to_owned()),
        Some(ProfileList::Loaded(_)) if rows.is_empty() => {
            Some(format!("No domain contains \"{}\".", state.filter.trim()))
        }
        Some(ProfileList::Loaded(_)) => None,
    };
    let picked = state.picked_here().len();
    let (footnote, footnote_tone) = match &state.outcome {
        None => (FOOTNOTE.to_owned(), FootnoteTone::Plain),
        Some(Ok(message)) => (message.clone(), FootnoteTone::Imported),
        Some(Err(message)) => (message.clone(), FootnoteTone::Failed),
    };
    let imported = state.imported();
    PickerView {
        title: TITLE,
        subtitle: state.project.clone(),
        description: format!("{DESCRIPTION} {next}"),
        browsers,
        domains_label: "Domains",
        picked_label: format!("{picked} of {} picked", state.selected_domains().len()),
        rows,
        list_note,
        footnote,
        footnote_tone,
        cta: if imported {
            "Close".to_owned()
        } else {
            format!("Import {}", plural(picked, "domain"))
        },
        cta_enabled: imported || (state.blocked.is_none() && picked > 0),
        cta_reason: state.blocked.clone().filter(|_| !imported),
    }
}

pub fn imported_words(imported: &Imported) -> String {
    let domains: Vec<String> = imported.domains.iter().map(ToString::to_string).collect();
    format!(
        "Imported {} for {}.",
        plural(imported.cookies, "cookie"),
        list(&domains)
    )
}

fn plural(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

#[cfg(test)]
#[path = "sign_in_picker_view_tests.rs"]
mod tests;
