use super::Repository;
use std::path::Path;

pub fn other_repository_notice(project: &str, repository: &Repository) -> String {
    format!(
        "This Project's saved sign-ins belong to {repository}, so this session starts signed out. Run `keek sign-ins forget {project}` to start them again from this repository."
    )
}

pub fn link_notice(project: &str, path: &Path) -> String {
    format!(
        "keek won't use {} in the saved sign-ins of {project}, because it is a symbolic link and could lead outside them. Run `keek sign-ins forget {project}` and sign in again.",
        path.display()
    )
}

pub const VERIFIER_NOTICE: &str = "This session runs with the Project's saved sign-ins, so it may be signed in to a real account. Don't change account data or settings, and don't sign in or out.";

pub fn copy_notice(project: &str) -> String {
    format!(
        "Another session of {project} holds its saved sign-ins, so this session starts from a copy of them. Sign-in changes in this session are not kept."
    )
}

pub fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [only] => only.clone(),
        [first, second] => format!("{first} and {second}"),
        [init @ .., last] => format!("{}, and {last}", init.join(", ")),
    }
}

pub fn evidence_line(subject: &str) -> String {
    format!(
        "Ran with saved sign-ins for {subject}. The video may show your account and its conversations, so watch it before you attach it to a pull request."
    )
}

#[cfg(test)]
mod tests {
    use super::{
        Repository, VERIFIER_NOTICE, copy_notice, evidence_line, list, other_repository_notice,
    };

    #[test]
    fn a_list_reads_as_a_serial_comma_sentence_part() {
        let items = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(list(&items(&["a"])), "a");
        assert_eq!(list(&items(&["a", "b"])), "a and b");
        assert_eq!(list(&items(&["a", "b", "c"])), "a, b, and c");
    }

    #[test]
    fn the_notices_and_the_evidence_line_read_as_the_spec_words_them() {
        assert_eq!(
            VERIFIER_NOTICE,
            "This session runs with the Project's saved sign-ins, so it may be signed in to a real account. Don't change account data or settings, and don't sign in or out."
        );
        assert_eq!(
            copy_notice("app"),
            "Another session of app holds its saved sign-ins, so this session starts from a copy of them. Sign-in changes in this session are not kept."
        );
        assert_eq!(
            evidence_line("claude.ai and anthropic.com"),
            "Ran with saved sign-ins for claude.ai and anthropic.com. The video may show your account and its conversations, so watch it before you attach it to a pull request."
        );
    }

    #[test]
    fn the_other_repository_notice_says_how_to_start_again() {
        assert_eq!(
            other_repository_notice(
                "claude-desktop",
                &Repository::new("https://github.com/o/r.git".into())
            ),
            "This Project's saved sign-ins belong to https://github.com/o/r.git, so this session starts signed out. Run `keek sign-ins forget claude-desktop` to start them again from this repository."
        );
    }
}
