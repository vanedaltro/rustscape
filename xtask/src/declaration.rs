//! Checks that a pull request carries the contributor declaration.

/// Words that identify the declaration line in the pull request template.
const DECLARATION: &str = "not derived from proprietary simulator source";

/// Checks the text in the `PR_BODY` environment variable.
pub fn check() -> Result<(), String> {
    let body = std::env::var("PR_BODY").unwrap_or_default();
    if is_declared(&body) {
        return Ok(());
    }
    Err("this pull request is incomplete: tick the contributor declaration from \
         .github/pull_request_template.md in its description (see CONTRIBUTING.md)"
        .to_owned())
}

fn is_declared(body: &str) -> bool {
    body.lines().any(|line| {
        let line = line.trim_start().to_lowercase();
        ["- [x]", "* [x]"].iter().any(|mark| line.starts_with(mark)) && line.contains(DECLARATION)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = include_str!("../../.github/pull_request_template.md");

    #[test]
    fn untouched_template_is_incomplete() {
        assert!(TEMPLATE.contains(DECLARATION));
        assert!(!is_declared(TEMPLATE));
    }

    #[test]
    fn ticked_template_is_complete() {
        assert!(is_declared(&TEMPLATE.replace("- [ ]", "- [x]")));
        assert!(is_declared(&TEMPLATE.replace("- [ ]", "- [X]").replace('\n', "\r\n")));
    }

    #[test]
    fn missing_declaration_is_incomplete() {
        assert!(!is_declared(""));
        assert!(!is_declared("- [x] Tests pass"));
    }

    #[test]
    fn template_links_to_the_contribution_rules() {
        assert!(TEMPLATE.contains("/CONTRIBUTING.md)"));
        assert!(include_str!("../../CONTRIBUTING.md").contains(DECLARATION));
    }
}
