pub mod bar_state;
pub mod build_id;
pub mod catalog;
pub mod chapters;
pub mod checklist;
pub mod clock;
pub mod compositor;
pub mod config;
pub mod connect_exec;
pub mod daemon;
pub mod daemon_client;
pub mod daemon_launch;
mod default_browser;
pub mod driver;
pub mod editor;
pub mod evidence;
pub mod history;
pub mod icons;
pub mod ipc;
pub mod lan_block;
pub mod mcp;
pub mod omarchy_toggles;
pub mod paths;
pub mod process;
pub mod project;
pub mod project_prepare;
pub mod registry;
mod reminder;
pub mod report;
pub mod sandbox;
pub mod security_context;
pub mod session;
pub mod session_cli;
pub mod session_factory;
pub mod session_folder;
pub mod sign_ins;
pub mod takeover_clipboard;
pub mod timeline;
pub mod timeline_close;
pub mod title_card;
pub mod toolchain;
pub mod verifier_protocol;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

mod session_evidence;

pub mod open_progress;

mod session_project;

pub mod credential_scrub;
pub mod credentials;
pub mod hypr;
pub mod places;
pub mod rail_stills;
pub mod revision;
mod session_messages;
pub mod slots;
pub mod viewer;
mod window_placement;
pub mod window_seat;

mod session_journal;

pub mod attempts;
pub mod decision_model;
pub mod session_frame;
pub mod step_candidates;
pub mod step_candidates_tree;
pub mod step_policy;
pub mod step_replay;

mod window_guard;

pub mod test_files;
