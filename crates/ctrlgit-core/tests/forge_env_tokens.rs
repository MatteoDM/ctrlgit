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
}
