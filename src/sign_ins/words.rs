use super::Repository;

pub fn other_repository_notice(project: &str, repository: &Repository) -> String {
    format!(
        "This Project's saved sign-ins belong to {repository}, so this session starts signed out. Run `keek sign-ins forget {project}` to start them again from this repository."
    )
}

#[cfg(test)]
mod tests {
    use super::{Repository, other_repository_notice};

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
