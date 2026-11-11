//! The `.gitignore` and license templates of the Init tab, built into the binary: they work
//! offline and behind a company proxy, and cost nothing until read (the pages of a binary are
//! loaded when touched).
//!
//! - `.gitignore`: [github/gitignore](https://github.com/github/gitignore) (CC0-1.0), the
//!   templates at its root and in `Global/` (editors, operating systems).
//! - Licenses: [choosealicense.com](https://github.com/github/choosealicense.com) (MIT), the
//!   texts GitHub offers when it creates a repository.
//!
//! `scripts/update_templates.py` imports them into `crates/ctrlgit-core/templates/` and writes
//! `index.rs`.

mod index;

/// One `.gitignore` template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GitignoreTemplate {
    /// Its file name without `.gitignore`: `Rust`, `VisualStudio`, `macOS`.
    pub name: &'static str,
    /// From `Global/`: an editor, an operating system or a tool rather than a language.
    pub global: bool,
    pub text: &'static str,
}

/// One license.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LicenseTemplate {
    /// choosealicense.com's key: `mit`, `apache-2.0`.
    pub key: &'static str,
    pub spdx_id: &'static str,
    /// `MIT License`.
    pub title: &'static str,
    /// One of the licenses choosealicense.com puts first (MIT, Apache 2.0, GPL v3).
    pub featured: bool,
    /// What it allows and asks, in a sentence or two.
    pub description: &'static str,
    /// Its text, with `[year]`, `[fullname]` and the like to fill in ([`Self::fill`]).
    pub text: &'static str,
}

/// What fills a license's blanks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LicenseFields {
    /// `[year]`.
    pub year: String,
    /// `[fullname]`: the copyright holder.
    pub fullname: String,
    /// `[project]`.
    pub project: String,
    /// `[email]`.
    pub email: String,
}

impl LicenseTemplate {
    /// The text with the blanks choosealicense.com says to fill (`[year]`, `[fullname]`,
    /// `[project]`, `[email]`) filled, those with no value left as they are. Other brackets
    /// (Apache's appendix, `[yyyy] [name of copyright owner]`) are instructions of the license
    /// itself and stay.
    pub fn fill(&self, fields: &LicenseFields) -> String {
        let mut text = self.text.to_string();
        for (blank, value) in [
            ("[year]", &fields.year),
            ("[fullname]", &fields.fullname),
            ("[project]", &fields.project),
            ("[email]", &fields.email),
        ] {
            let value = value.trim();
            if !value.is_empty() {
                text = text.replace(blank, value);
            }
        }
        text
    }
}

/// Every `.gitignore` template, by name ignoring case.
pub fn gitignore_templates() -> &'static [GitignoreTemplate] {
    index::GITIGNORES
}

/// The `.gitignore` template named `name` (ignoring case).
pub fn gitignore_template(name: &str) -> Option<&'static GitignoreTemplate> {
    index::GITIGNORES
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(name.trim()))
}

/// Every license, by title.
pub fn license_templates() -> &'static [LicenseTemplate] {
    index::LICENSES
}

/// The license whose key or SPDX id is `key` (ignoring case).
pub fn license_template(key: &str) -> Option<&'static LicenseTemplate> {
    let key = key.trim();
    index::LICENSES
        .iter()
        .find(|l| l.key.eq_ignore_ascii_case(key) || l.spdx_id.eq_ignore_ascii_case(key))
}

/// The `.gitignore` made of the templates `names`, in that order: one as it is; several each
/// under a `### Name ###` heading, a blank line between them. Unknown names are left out.
pub fn combined_gitignore(names: &[&str]) -> String {
    let templates: Vec<&GitignoreTemplate> = names
        .iter()
        .filter_map(|name| gitignore_template(name))
        .collect();
    let mut out = String::new();
    for template in &templates {
        if templates.len() > 1 {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("### {} ###\n", template.name));
        }
        out.push_str(template.text);
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

/// A README for a new repository: its name as the title, and its description.
pub fn readme(name: &str, description: &str) -> String {
    let name = name.trim();
    let description = description.trim();
    if description.is_empty() {
        format!("# {name}\n")
    } else {
        format!("# {name}\n\n{description}\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_templates_are_built_in_and_found_by_name() {
        assert!(gitignore_templates().len() > 200);
        let names: Vec<&str> = gitignore_templates().iter().map(|t| t.name).collect();
        let mut sorted = names.clone();
        sorted.sort_by_key(|n| n.to_lowercase());
        assert_eq!(names, sorted, "sorted by name ignoring case");
        for (name, global) in [("Rust", false), ("Node", false), ("macOS", true)] {
            let template = gitignore_template(&name.to_lowercase()).unwrap();
            assert_eq!(template.name, name);
            assert_eq!(template.global, global);
            assert!(!template.text.is_empty());
        }
        assert!(
            gitignore_template("Rust")
                .unwrap()
                .text
                .contains("Generated by Cargo")
        );
        // A symbolic link of the source repository is the file it points to.
        assert!(gitignore_template("Clojure").unwrap().text.contains('\n'));
        // The carriage return of `Icon[\r]` is kept: it is what the pattern matches.
        assert!(
            gitignore_template("macOS")
                .unwrap()
                .text
                .contains("Icon[\r]")
        );
    }

    #[test]
    fn the_licenses_fill_the_blanks_choosealicense_names() {
        let mit = license_template("MIT").unwrap();
        assert_eq!(mit.title, "MIT License");
        assert!(mit.featured);
        assert!(!mit.text.starts_with("---"), "no front matter");
        assert!(!mit.text.contains('\r'));
        let filled = mit.fill(&LicenseFields {
            year: "2026".into(),
            fullname: "Ada Lovelace".into(),
            ..Default::default()
        });
        assert!(
            filled.contains("Copyright (c) 2026 Ada Lovelace"),
            "{filled}"
        );

        let apache = license_template("apache-2.0").unwrap();
        let filled = apache.fill(&LicenseFields {
            year: "2026".into(),
            fullname: "Ada".into(),
            ..Default::default()
        });
        assert!(filled.contains("[yyyy] [name of copyright owner]"));
        // A blank without a value stays, for the user to fill.
        assert!(
            mit.fill(&LicenseFields::default())
                .contains("[year] [fullname]")
        );
        assert!(license_templates().len() >= 13);
    }

    #[test]
    fn several_gitignores_go_under_their_headings() {
        assert_eq!(
            combined_gitignore(&["Rust"]),
            gitignore_template("Rust").unwrap().text
        );
        let both = combined_gitignore(&["Rust", "nothing-such", "macOS"]);
        assert!(both.starts_with("### Rust ###\n"));
        assert!(both.contains("\n\n### macOS ###\n"));
        assert!(both.ends_with('\n'));
        assert_eq!(combined_gitignore(&[]), "");
        assert_eq!(readme(" app ", ""), "# app\n");
        assert_eq!(readme("app", " A tool. "), "# app\n\nA tool.\n");
    }
}
