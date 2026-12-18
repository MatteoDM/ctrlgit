//! The forge tokens CtrlGit takes from the environment go only to the server they are for. A
//! file of its own: it sets environment variables, which every test of a binary shares.

mod common;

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

    // Review 2026-11-18, M1: a token of the environment never goes in clear text, even to the
    // server it is for: `http://`, or a bare `host:8080`, which is asked on http.
    for (provider, host) in [
        (ForgeProvider::GitHub, "http://ghe.corp.example.org"),
        (ForgeProvider::GitHub, "ghe.corp.example.org:8080"),
        (ForgeProvider::GitLab, "http://gitlab.corp.example.org"),
    ] {
        assert_eq!(
            get_saved_forge_token(provider, host),
            None,
            "{provider:?} {host}"
        );
    }

    // CI status asks the GitHub CLI when nothing else answers: `gh auth token --hostname`
    // answers with GH_ENTERPRISE_TOKEN for any host but github.com, so gh gets none of the
    // environment's tokens and gives only what it keeps for that server (here, a stand-in).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let bin = config_dir.join("bin");
        std::fs::create_dir_all(&bin).expect("bin folder");
        let gh = bin.join("gh");
        std::fs::write(
            &gh,
            "#!/bin/sh\nif [ -n \"$GH_ENTERPRISE_TOKEN$GH_TOKEN$GITHUB_TOKEN\" ]; then echo \"$GH_ENTERPRISE_TOKEN$GH_TOKEN\"; else echo kept-for-this-host; fi\n",
        )
        .expect("write gh");
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).expect("chmod gh");
        let path = std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        )))
        .expect("a PATH");
        unsafe {
            std::env::set_var("PATH", path);
            std::env::set_var("GH_TOKEN", "github-secret");
        }
        let info = ctrlgit_core::forge::ForgeRemoteInfo {
            provider: ForgeProvider::GitHub,
            host: "github.example-attacker.com".to_string(),
            project_path: "a/b".to_string(),
            remote_name: "origin".to_string(),
        };
        assert_eq!(
            ctrlgit_core::ci_status::ci_token(&info).as_deref(),
            Some("kept-for-this-host"),
            "gh was given an environment token for another server"
        );
    }
    let _ = std::fs::remove_dir_all(&config_dir);
}

/// Cloud services answer on https only: a remote that names them with `http://` or a port gets
/// their API on https at its own port, where a token may go.
#[test]
fn a_cloud_service_is_always_reached_on_https() {
    use ctrlgit_core::forge::{github_api_base, normalize_forge_endpoint};
    for (raw, default) in [
        ("http://github.com:80", "github.com"),
        ("github.com:8080", "github.com"),
        ("http://gitlab.com", "gitlab.com"),
        ("dev.azure.com:80/org", "dev.azure.com"),
    ] {
        let (scheme, host_port, _, base) = normalize_forge_endpoint(raw, default);
        assert_eq!(scheme, "https", "{raw}");
        assert!(!host_port.contains(':'), "{raw}: {host_port}");
        assert!(base.starts_with("https://"), "{raw}: {base}");
    }
    let (scheme, host_port, ..) = normalize_forge_endpoint("http://github.com:80", "github.com");
    assert_eq!(
        github_api_base(&scheme, &host_port),
        "https://api.github.com"
    );
    // A server of one's own keeps what it was given.
    let (scheme, host_port, ..) = normalize_forge_endpoint("http://tfs.corp.example:8080/tfs", "");
    assert_eq!(
        (scheme.as_str(), host_port.as_str()),
        ("http", "tfs.corp.example:8080")
    );
}

/// Review 2026-11-18, M1: a remote written `https://<server>:8080/…` is read on https. The port
/// alone used to make it http, and the token of that server (the GitHub CLI's, the environment's)
/// went there in clear text as soon as the repository opened.
#[test]
fn an_https_remote_with_a_port_is_read_on_https() {
    use ctrlgit_core::forge::{ForgeHosts, normalize_forge_endpoint, parse_forge_url_with};
    let hosts = ForgeHosts::from_integrations(&Default::default());
    for url in [
        "https://github.corp.example.org:8080/acme/app.git",
        "https://gitlab.corp.example.org:80/acme/app.git",
        "https://tfs.corp.example.org:8080/tfs/Coll/_git/app",
    ] {
        let (_, host, _) = parse_forge_url_with(url, &hosts).expect(url);
        let (scheme, host_port, ..) = normalize_forge_endpoint(&host, "");
        assert_eq!(scheme, "https", "{url} -> {host}");
        assert!(
            host_port.ends_with(":8080") || host_port.ends_with(":80"),
            "{url} -> {host_port}"
        );
    }
    // Written with http, a server of one's own stays what its remote says.
    let (_, host, _) =
        parse_forge_url_with("http://tfs.corp.example.org:8080/tfs/Coll/_git/app", &hosts)
            .expect("http remote");
    assert_eq!(normalize_forge_endpoint(&host, "").0, "http");
}
