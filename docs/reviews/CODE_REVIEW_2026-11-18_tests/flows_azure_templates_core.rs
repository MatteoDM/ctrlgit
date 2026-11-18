//! Review 2026-11-18, M39 (reported by Matteo after the review): Azure DevOps' default
//! `pull_request_template.md` missing from the templates of Create Pull Request. Core test; to run
//! it, put it in `crates/ctrlgit-core/tests/pull_request_proposal.rs`, whose helpers it uses.

/// With a template for the target branch (`pull_request_template/branches/main.md`), Azure DevOps
/// starts the description from it, as CtrlGit does; but `.azuredevops/pull_request_template.md`
/// then vanishes from the window's *Template* list, while the other templates of the folder stay.
#[test]
fn azure_devops_lists_its_default_template_beside_the_target_branch_s() {
    let repo = repo_with(&[
        (".azuredevops/pull_request_template.md", "default"),
        (".azuredevops/pull_request_template/bug.md", "bug"),
        (".azuredevops/pull_request_template/branches/main.md", "for main"),
    ]);
    let proposal = propose(&repo, ForgeProvider::AzureDevOps);
    assert_eq!(proposal.body, "for main", "the target branch's template starts it");
    let paths: Vec<&str> = proposal.templates.iter().map(|t| t.path.as_str()).collect();
    assert!(
        paths.contains(&".azuredevops/pull_request_template.md"),
        "the default template can't be chosen: {paths:?}"
    );
}

/// What each layout gives (printed): only the one with a template for the target branch loses
/// the default.
#[test]
fn probe_azure_devops_default_template_layouts() {
    let layouts: Vec<(&str, Vec<(&str, &str)>)> = vec![
        ("default only", vec![(".azuredevops/pull_request_template.md", "default")]),
        (
            "default and others",
            vec![
                (".azuredevops/pull_request_template.md", "default"),
                (".azuredevops/pull_request_template/bug.md", "bug"),
                (".azuredevops/pull_request_template/feature.md", "feature"),
            ],
        ),
        (
            "default, others and a branch template for the target",
            vec![
                (".azuredevops/pull_request_template.md", "default"),
                (".azuredevops/pull_request_template/bug.md", "bug"),
                (".azuredevops/pull_request_template/branches/main.md", "for main"),
            ],
        ),
        (
            "default and a branch template for another branch",
            vec![
                (".azuredevops/pull_request_template.md", "default"),
                (".azuredevops/pull_request_template/branches/develop.md", "for develop"),
            ],
        ),
        (
            "default named in capitals, others",
            vec![
                (".azuredevops/PULL_REQUEST_TEMPLATE.md", "default"),
                (".azuredevops/pull_request_template/bug.md", "bug"),
            ],
        ),
    ];
    for (what, files) in layouts {
        let repo = repo_with(&files);
        let proposal = propose(&repo, ForgeProvider::AzureDevOps);
        let paths: Vec<&str> = proposal.templates.iter().map(|t| t.path.as_str()).collect();
        println!("{what}: body {:?}, default {:?}, listed {paths:?}", proposal.body, proposal.template);
    }
}
