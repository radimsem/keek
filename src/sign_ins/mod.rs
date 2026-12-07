pub mod availability;
pub mod binding;
pub mod browser;
pub mod chromium;
pub mod cli;
pub mod cookie;
pub mod crypto;
pub mod firefox;
mod firefox_profile;
pub mod host;
pub mod import;
pub mod in_use;
mod ini;
mod links;
pub mod repository;
mod sqlite;
pub mod store;
pub mod words;

#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod kept_link_tests;
#[cfg(test)]
mod stores_tests;
#[cfg(test)]
mod write_tests;

pub use binding::{SessionOutcome, SessionSignIns, SignInsRole, for_session};
pub use browser::{Browser, Family, session_browser};
pub use repository::{Repository, repository_of};
pub use store::{Claim, Domain, ProjectSignIns, SignInsRecord, UNUSED_LIMIT, expire};
