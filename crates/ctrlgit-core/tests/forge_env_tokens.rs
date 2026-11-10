//! The forge tokens CtrlGit takes from the environment go only to the server they are for. A
//! file of its own: it sets environment variables, which every test of a binary shares.

use ctrlgit_core::forge::{ForgeProvider, get_saved_forge_token};

#[test]
fn the_enterprise_token_goes_only_to_the_configured_server() {
    let config_dir = std::env::temp_dir().join(format!("ctrlgit_forge_env_{}", std::process::id()));
    std::fs::create_dir_all(&config_dir).expect("config folder");
    // SAFETY: the only test of this binary; nothing else reads the environment meanwhile.
    unsafe {
        std::env::set_var(ctrlgit_core::config::CONFIG_DIR_ENV, &config_dir);
        std::env::set_var("GH_ENTERPRISE_TOKEN", "enterprise-secret");
        std::env::set_var("GITLAB_TOKEN", "gitlab-secret");
        std::env::remove_var("GH_HOST");
        std::env::remove_var("GITLAB_HOST");
    }

    // A remote whose host merely contains "github": the repository could come from anyone.
    for host in [
        "github.example-attacker.com",
        "mygithub.dev",
        "https://github.corp.example.org",
    ] {
        assert_eq!(
            get_saved_forge_token(ForgeProvider::GitHub, host),
            None,
            "{host}"
        );
    }
    assert_eq!(
        get_saved_forge_token(ForgeProvider::GitLab, "gitlab.example-attacker.com"),
        None
    );

    // The server the user named.
    unsafe {
        std::env::set_var("GH_HOST", "github.corp.example.org");
    }
    assert_eq!(
        get_saved_forge_token(ForgeProvider::GitHub, "https://github.corp.example.org").as_deref(),
        Some("enterprise-secret")
    );
    assert_eq!(
        get_saved_forge_token(ForgeProvider::GitHub, "github.example-attacker.com"),
        None
    );
    assert_eq!(
        get_saved_forge_token(ForgeProvider::GitLab, "gitlab.com").as_deref(),
        Some("gitlab-secret")
    );

    // The servers of Settings' *Self-hosted servers*, by their service: a GitHub Enterprise
    // listed there, and one an older version named as the GitHub account's host (moved there
    // when the file is read), get the enterprise token; a GitLab Self-Managed server the GitLab
    // one. A server listed for another service gets neither.
    unsafe {
        std::env::remove_var("GH_HOST");
    }
    std::fs::write(
        config_dir.join("config.json"),
        r#"{"ctrlgit.integrations": {
            "github": {"host": "github.old-settings.example.org"},
            "custom_hosts": [
                {"host": "https://ghe.corp.example.org", "kind": "githubEnterprise"},
                {"host": "gitlab.corp.example.org", "kind": "gitlabSelfManaged"},
                {"host": "tfs.corp.example.org", "kind": "azureDevOpsServer"}
            ]
        }}"#,
    )
    .expect("config file");
    for (provider, host, token) in [
        (
            ForgeProvider::GitHub,
            "ghe.corp.example.org",
            Some("enterprise-secret"),
        ),
        (
            ForgeProvider::GitHub,
            "github.old-settings.example.org",
            Some("enterprise-secret"),
        ),
        (
            ForgeProvider::GitLab,
            "gitlab.corp.example.org",
            Some("gitlab-secret"),
        ),
        (ForgeProvider::GitHub, "tfs.corp.example.org", None),
        (ForgeProvider::GitLab, "ghe.corp.example.org", None),
        (ForgeProvider::GitHub, "github.corp.example.org", None),
    ] {
        assert_eq!(
            get_saved_forge_token(provider, host).as_deref(),
            token,
            "{provider:?} {host}"
        );
    }
    let _ = std::fs::remove_dir_all(&config_dir);
}
