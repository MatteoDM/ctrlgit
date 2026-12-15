//! Settings → SSH: the connection mode, a key generated and used, host key checking, the known
//! hosts, and a key made from an account's card and added to it. The child process's `.ssh` is
//! the test area's (`ssh::SSH_DIR_ENV`), never the user's.

use super::*;
use crate::settings::{ForgeTestTarget, SettingsCategory};
use ctrlgit_core::ssh::current_command;
use std::io::{BufRead, BufReader, Read, Write};

fn open_ssh_page(d: &mut Driver) {
    d.key(Key::Comma, Modifiers::CTRL);
    d.click_label("SSH");
    d.settle();
}

/// Scrolls the Settings content by `notches` wheel notches: down when positive.
fn scroll_settings(d: &mut Driver, notches: i32) {
    let over = pos2(900.0, 520.0);
    d.step(vec![Event::PointerMoved(over)]);
    for _ in 0..notches.abs() {
        d.step(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -120.0 * notches.signum() as f32),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]);
    }
    d.settle();
}

pub(super) const GITHUB_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
const GITLAB_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAfuCHKVTjquxvt6CM6tdG4SLp1Btn/nOeHHE5UOzRdf";

/// Settings left while the key is being made: it is still set up and saved then, not when
/// Settings opens again (or never, when CtrlGit closes first).
#[test]
fn e2e_a_key_made_while_settings_is_left_is_still_used() {
    run_isolated!(
        "e2e_a_key_made_while_settings_is_left_is_still_used",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            open_ssh_page(&mut d);
            d.click_label("\u{E2D6} Generate SSH Key…");
            let private = area.join(".ssh").join("ctrlgit_ed25519");
            {
                let form = d
                    .app
                    .settings_state
                    .ssh
                    .generate
                    .as_mut()
                    .expect("the form");
                form.passphrase = "a long pass phrase".to_string();
                form.confirm = "a long pass phrase".to_string();
            }
            let viewport = d.viewport;
            d.viewport = vec2(viewport.x, 1800.0);
            d.settle();
            // What egui keeps of the passphrase fields: their undo history holds what they held,
            // as after the user typed it.
            let secret = "a long pass phrase";
            let kept = |d: &Driver| {
                crate::settings::PASSPHRASE_FIELDS.iter().any(|label| {
                    d.ctx.data(|data| {
                        data.get_temp::<egui::text_edit::TextEditState>(
                            crate::settings::passphrase_field_id(label),
                        )
                        .is_some_and(|state| {
                            // Every state the undo history goes back to.
                            let mut undoer = state.undoer();
                            let mut at = (egui::text::CCursorRange::default(), String::new());
                            while let Some(before) = undoer.undo(&at) {
                                if before.1.contains(secret) {
                                    return true;
                                }
                                at = before.clone();
                            }
                            false
                        })
                    })
                })
            };
            for label in crate::settings::PASSPHRASE_FIELDS {
                let mut undoer = egui::util::undoer::Undoer::default();
                undoer.add_undo(&(egui::text::CCursorRange::default(), secret.to_string()));
                let mut state = egui::text_edit::TextEditState::default();
                state.set_undoer(undoer);
                d.ctx.data_mut(|data| {
                    data.insert_temp(crate::settings::passphrase_field_id(label), state)
                });
            }
            assert!(kept(&d));
            d.click_label("Generate");
            assert!(d.app.settings_state.ssh.generating(), "being made");
            assert!(!kept(&d), "the copies of the passphrase are dropped");
            d.app.active_tab = AppTab::Graph;
            d.run_until("the key to be set up", |app| {
                !app.settings_state.ssh.generating()
            });
            assert_eq!(d.app.active_tab, AppTab::Graph, "Settings stayed closed");
            assert_eq!(d.app.config.ssh_mode, "ctrlgitKey");
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(saved.ssh_mode, "ctrlgitKey");
            assert_eq!(saved.ssh_private_key_path, private.to_string_lossy());
        }
    );
}

#[test]
fn e2e_the_ssh_page_generates_a_key_and_git_connects_with_it() {
    run_isolated!(
        "e2e_the_ssh_page_generates_a_key_and_git_connects_with_it",
        |area| {
            let mut d = Driver::open(&fixture_repo(area));
            open_ssh_page(&mut d);
            assert_eq!(d.app.config.ssh_mode, "system");
            assert_eq!(current_command(), None);
            assert!(d.has("No key chosen"));
            assert_eq!(d.toggled("System (ssh as configured)"), Some(true));

            d.click_label("\u{E2D6} Generate SSH Key…");
            let private = area.join(".ssh").join("ctrlgit_ed25519");
            let public = area.join(".ssh").join("ctrlgit_ed25519.pub");
            {
                let form = d
                    .app
                    .settings_state
                    .ssh
                    .generate
                    .as_mut()
                    .expect("the form");
                assert_eq!(PathBuf::from(&form.path), private);
                // What the user types in the two password fields.
                form.passphrase = "a long pass phrase".to_string();
                form.confirm = "a long pass phrase".to_string();
            }
            // The form opens under the key card: the whole page in view.
            let viewport = d.viewport;
            d.viewport = vec2(viewport.x, 1800.0);
            d.settle();
            d.click_label("Generate");
            d.run_until("the key to be made and read back", |app| {
                app.settings_state.ssh.key().is_some()
            });

            assert!(private.is_file() && public.is_file());
            let config = &d.app.config;
            assert_eq!(config.ssh_mode, "ctrlgitKey", "a key generated is used");
            assert_eq!(config.ssh_private_key_path, private.to_string_lossy());
            assert_eq!(config.ssh_public_key_path, public.to_string_lossy());
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(saved.ssh_mode, "ctrlgitKey");
            assert_eq!(saved.ssh_private_key_path, private.to_string_lossy());
            assert!(
                d.app.settings_state.ssh.generate.is_none(),
                "the form closed"
            );
            let key = d.app.settings_state.ssh.key().cloned().expect("the key");
            assert_eq!(key.encrypted, Some(true));
            d.settle();
            assert!(
                d.has_text_starting_with(&format!("ssh-ed25519 {}", key.fingerprint)),
                "{:?}",
                d.visible_labels()
            );
            let command = current_command().expect("git gets a command");
            assert!(
                command.contains("ctrlgit_ed25519' -o IdentitiesOnly=yes")
                    && command.ends_with("-o StrictHostKeyChecking=ask"),
                "{command}"
            );

            // Remembering its passphrase is a choice, none at first; chosen, the page says when
            // it will be asked, and when the keychain can't be used. (Keeping, saving and giving
            // it: apps/ctrlgit/tests/askpass.rs.)
            assert_eq!(d.app.config.ssh_passphrase_storage, "ask");
            assert_eq!(d.toggled("Ask every time"), Some(true));
            d.click_label("Remember until CtrlGit closes");
            assert_eq!(d.app.config.ssh_passphrase_storage, "session");
            assert_eq!(
                ctrlgit_core::config::load_config().ssh_passphrase_storage,
                "session"
            );
            d.settle();
            assert!(
                d.has("Asked once per key, the next time ssh needs it, then remembered"),
                "{:?}",
                d.visible_labels()
            );
            // The keychain says what then protects a passphrase; this test's CtrlGit has none, so
            // the page says it lasts the session only.
            d.click_label("Remember in the system keychain");
            assert_eq!(d.app.config.ssh_passphrase_storage, "keychain");
            d.settle();
            assert!(
                d.has_text_starting_with(
                    "In the keychain a passphrase is protected by your sign-in to this computer"
                ),
                "{:?}",
                d.visible_labels()
            );
            assert!(
                d.has_text_starting_with("The system keychain can't be used ("),
                "{:?}",
                d.visible_labels()
            );
            d.click_label("Ask every time");
            assert_eq!(d.app.config.ssh_passphrase_storage, "ask");
            d.settle();
            assert!(!d.has_text_starting_with("Asked once"));

            // A second key never takes the first one's name.
            d.click_label("\u{E2D6} Generate SSH Key…");
            assert_eq!(
                PathBuf::from(&d.app.settings_state.ssh.generate.as_ref().unwrap().path),
                area.join(".ssh").join("ctrlgit_ed25519_2")
            );
            scroll_settings(&mut d, 6);
            let problems = d.layout_problems();
            assert!(problems.is_empty(), "{problems:#?}");
            d.click_label("Cancel");
            assert!(d.app.settings_state.ssh.generate.is_none());
            scroll_settings(&mut d, -20);

            d.click_label("\u{E1CA} Copy Public Key");
            assert!(d.has("Copied the public key"));

            d.click_label("Trust new hosts, refuse changed keys");
            assert_eq!(d.app.config.ssh_strict_host_key_checking, "acceptNew");
            d.settle();
            assert!(
                current_command()
                    .unwrap()
                    .ends_with("StrictHostKeyChecking=accept-new")
            );

            d.click_label("Local SSH agent");
            assert_eq!(d.app.config.ssh_mode, "localAgent");
            d.settle();
            let agent = current_command().expect("the agent's ssh");
            assert!(!agent.contains("ctrlgit_ed25519"), "{agent}");

            d.click_label("System (ssh as configured)");
            d.settle();
            assert_eq!(current_command(), None);
            assert_eq!(
                d.app.config.ssh_private_key_path,
                private.to_string_lossy(),
                "the key is kept for when it is chosen again"
            );
        }
    );
}

#[test]
fn e2e_the_ssh_page_lists_known_hosts_and_forgets_one() {
    run_isolated!(
        "e2e_the_ssh_page_lists_known_hosts_and_forgets_one",
        |area| {
            let ssh_dir = area.join(".ssh");
            fs::create_dir_all(&ssh_dir).unwrap();
            let known_hosts = ssh_dir.join("known_hosts");
            fs::write(
                &known_hosts,
                format!("# mine\ngithub.com,140.82.121.4 {GITHUB_KEY}\ngitlab.com {GITLAB_KEY}\n"),
            )
            .unwrap();
            let mut d = Driver::open(&fixture_repo(area));
            open_ssh_page(&mut d);
            d.run_until("the known hosts to be read", |app| {
                app.settings_state.ssh.known_hosts.is_some()
            });
            let hosts = d
                .app
                .settings_state
                .ssh
                .known_hosts
                .clone()
                .unwrap()
                .unwrap();
            assert_eq!(hosts.len(), 2);
            scroll_settings(&mut d, 20);
            assert!(
                d.has("github.com, 140.82.121.4"),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("gitlab.com"));

            d.app.settings_state.ssh.remove_input = "gitlab.com".to_string();
            d.settle();
            d.click_label("Forget Host");
            d.run_until("the host to be forgotten", |app| {
                app.settings_state.ssh.hosts_message.is_some()
                    && app.settings_state.ssh.known_hosts.as_ref().is_some()
            });
            assert_eq!(
                d.app.settings_state.ssh.hosts_message,
                Some(Ok("Forgot gitlab.com".to_string()))
            );
            assert_eq!(
                fs::read_to_string(&known_hosts).unwrap(),
                format!("# mine\ngithub.com,140.82.121.4 {GITHUB_KEY}\n")
            );
            d.run_until("the list to be read again", |app| {
                app.settings_state
                    .ssh
                    .known_hosts
                    .as_ref()
                    .is_some_and(|hosts| hosts.as_ref().is_ok_and(|hosts| hosts.len() == 1))
            });
        }
    );
}

/// A GitHub Enterprise server on 127.0.0.1 that takes one key: answers `201` to the first
/// request and sends its request line and body to the channel.
fn key_server() -> (String, crossbeam_channel::Receiver<(String, String)>) {
    key_server_answering("201 Created", r#"{"id": 1}"#)
}

/// [`key_server`] answering `status` and `answer` instead.
fn key_server_answering(
    status: &'static str,
    answer: &'static str,
) -> (String, crossbeam_channel::Receiver<(String, String)>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = crossbeam_channel::bounded(1);
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut reader = BufReader::new(stream.try_clone().expect("stream"));
        let mut first = String::new();
        let _ = reader.read_line(&mut first);
        let mut length = 0usize;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0; length];
        let _ = reader.read_exact(&mut body);
        let _ = stream.write_all(
            format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            )
            .as_bytes(),
        );
        let _ = tx.send((
            first.trim().to_string(),
            String::from_utf8_lossy(&body).into_owned(),
        ));
    });
    (base, rx)
}

#[test]
fn e2e_a_key_generated_from_an_account_is_added_to_it() {
    run_isolated!(
        "e2e_a_key_generated_from_an_account_is_added_to_it",
        |area| {
            let (server, asked) = key_server();
            // A second server that has the key already.
            let (other, _) = key_server_answering(
                "422 Unprocessable Entity",
                r#"{"message":"Validation Failed","errors":[{"message":"key is already in use"}]}"#,
            );
            let mut config = CtrlGitConfig::default();
            for host in [&server, &other] {
                config
                    .integrations
                    .custom_hosts
                    .push(ctrlgit_core::config::ForgeAccountConfig {
                        host: host.clone(),
                        token: "t0ken".to_string(),
                        kind: Some(ctrlgit_core::hosting::HostingKind::GitHubEnterprise),
                        ..Default::default()
                    });
            }
            let mut d = Driver::open_with_config(&fixture_repo(area), config);
            d.key(Key::Comma, Modifiers::CTRL);
            // The account's card sends to the SSH page, where the keys are (interface review
            // 0.33, D2).
            d.click_label("Cloud & Forge Integrations");
            d.click_label("Self-hosted servers");
            d.settle();
            assert!(
                d.widget_matches("\u{E2D6} Add SSH Key to GitHub Enterprise")
                    .is_empty()
            );
            let mut links: Vec<Pos2> = d
                .widget_matches("\u{E2D6} SSH Key…")
                .iter()
                .map(|w| w.center)
                .collect();
            links.sort_by(|a, b| a.y.total_cmp(&b.y));
            assert_eq!(links.len(), 2, "one per server: {:?}", d.visible_labels());
            d.click(links[0]);
            assert_eq!(d.app.settings_state.active_category, SettingsCategory::Ssh);
            d.viewport = vec2(1440.0, 1800.0);
            d.settle();

            // No key yet: each account offers to make one; the first server's.
            let mut generates: Vec<Pos2> = d
                .widget_matches("\u{E2D6} Generate SSH Key…")
                .iter()
                .map(|w| w.center)
                .collect();
            generates.sort_by(|a, b| a.y.total_cmp(&b.y));
            // The key card's, then one per account.
            assert_eq!(generates.len(), 3, "{:?}", d.visible_labels());
            d.click(generates[1]);
            assert_eq!(d.app.settings_state.active_category, SettingsCategory::Ssh);
            assert!(d.app.settings_state.ssh.generate.is_some());
            // The form opens under the key card: the whole page in view.
            d.viewport = vec2(1440.0, 1800.0);
            d.settle();
            d.click_label("Generate");
            let first = ForgeTestTarget::Server(0);
            d.run_until("the key to be added to the account", |app| {
                app.settings_state.ssh.upload_answer(first).is_some()
            });
            assert_eq!(
                d.app.settings_state.ssh.upload_answer(first),
                Some(&Ok("Added the key".to_string()))
            );

            let (request, body) = asked
                .recv_timeout(Duration::from_secs(5))
                .expect("the server was asked");
            assert!(request.starts_with("POST /api/v3/user/keys "), "{request}");
            let public = fs::read_to_string(area.join(".ssh").join("ctrlgit_ed25519.pub")).unwrap();
            assert!(
                body.contains(&format!("\"key\":\"{}\"", public.trim()))
                    && body.contains("\"title\":\"CtrlGit"),
                "{body}"
            );

            // With a key, each account adds it directly.
            d.settle();
            assert!(
                !d.widget_matches("\u{E2D6} Add SSH Key to GitHub Enterprise")
                    .is_empty(),
                "{:?}",
                d.visible_labels()
            );
            assert!(d.has("Added the key"));

            // Adding it to the second account keeps what the first said: found with real
            // accounts, the first one's note (a page to paste the key on) went away.
            let second = ForgeTestTarget::Server(1);
            // Both server cards in view, the second below the first.
            d.viewport = vec2(1440.0, 1800.0);
            d.settle();
            let mut adds: Vec<Pos2> = d
                .widget_matches("\u{E2D6} Add SSH Key to GitHub Enterprise")
                .iter()
                .map(|w| w.center)
                .collect();
            adds.sort_by(|a, b| a.y.total_cmp(&b.y));
            assert_eq!(adds.len(), 2, "{:?}", d.visible_labels());
            d.click(adds[1]);
            d.run_until("the second server to answer", |app| {
                app.settings_state.ssh.upload_answer(second).is_some()
            });
            d.settle();
            assert_eq!(
                d.app.settings_state.ssh.upload_answer(second),
                Some(&Ok("GitHub Enterprise already has this key.".to_string()))
            );
            assert_eq!(
                d.app.settings_state.ssh.upload_answer(first),
                Some(&Ok("Added the key".to_string()))
            );
            assert!(d.has("Added the key") && d.has("GitHub Enterprise already has this key."));
        }
    );
}
