//! The models a provider offers, asked of the provider itself: no name is written in CtrlGit,
//! so the list follows the provider's own releases. Every API has a request that lists them
//! (OpenAI and the servers that speak its API, Anthropic, Gemini, Ollama); of the CLIs only
//! Antigravity (`agy models`) and Codex (`codex debug models`) have a command that does.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use super::{AiCli, AiConfig, AiProvider, AiRecipient, RunFolder, route_among};
use crate::forge::find_cli_binary;
use crate::git::exec::{RunStop, run_stoppable};

/// How long the list may take. It holds no prompt, and the page waits for it.
const LIST_TIMEOUT_SECONDS: u32 = 30;

/// The most pages read from a provider that pages its answer: some thousand models, past any
/// provider's list, so that an answer always pointing at a next page ends.
const MOST_PAGES: usize = 20;

/// A model the provider lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiModel {
    /// The name to choose, as the provider gives it and as it goes back to it.
    pub id: String,
    /// The provider's own name for it ("Claude Opus 5.5"), empty when it gives none.
    pub label: String,
}

impl AiModel {
    fn new(id: &str, label: &str) -> Self {
        Self {
            id: id.trim().to_string(),
            label: label.trim().to_string(),
        }
    }
}

/// The models the recipient of these settings offers, asked of it: of the API at the endpoint,
/// with the key, or of the CLI. It blocks on the network or a process for up to
/// [`LIST_TIMEOUT_SECONDS`]: never call it from the UI thread.
pub fn list_ai_models(config: &AiConfig) -> Result<Vec<AiModel>, String> {
    let recipient = route_among(config, |cli| find_cli_binary(cli.binary()).is_some())?;
    match recipient {
        AiRecipient::Cli(cli @ AiCli::Antigravity) => {
            cli_models(cli, &["models"]).and_then(|(out, err)| listed_by_agy(&out, &err))
        }
        AiRecipient::Cli(cli @ AiCli::Codex) => {
            cli_models(cli, &["debug", "models"]).and_then(|(out, err)| {
                codex_models(&out).map_err(|error| with_what_it_said(error, &err))
            })
        }
        AiRecipient::Cli(_) => Err(recipient.unlisted_models().unwrap_or_default()),
        AiRecipient::Endpoint => endpoint_models(config),
    }
}

/// What `cli args` prints on its output and on its errors, run as the AI's requests are: in an
/// empty folder of its own.
fn cli_models(cli: AiCli, args: &[&str]) -> Result<(String, String), String> {
    let binary =
        find_cli_binary(cli.binary()).ok_or_else(|| format!("{} was not found.", cli.name()))?;
    let folder = RunFolder::new()?;
    let mut cmd = std::process::Command::new(binary);
    crate::git::exec::hide_console_window(&mut cmd);
    cmd.current_dir(&folder.0).args(args);
    let output = run_stoppable(
        cmd,
        b"",
        Duration::from_secs(u64::from(LIST_TIMEOUT_SECONDS)),
        &AtomicBool::new(false),
    )
    .map_err(|stop| match stop {
        RunStop::Failed(error) => format!("Could not run {}: {error}", cli.name()),
        RunStop::TimedOut => format!(
            "{} listed no models in {LIST_TIMEOUT_SECONDS} seconds.",
            cli.name()
        ),
        RunStop::Cancelled => "The request was cancelled.".to_string(),
    })?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if output.status.success() {
        // A CLI that says why it lists nothing may say it on stderr and still end well.
        return Ok((stdout, stderr));
    }
    let reason = [stderr.trim(), stdout.trim()]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or("no reason given");
    Err(format!(
        "{} could not list its models: {}",
        cli.name(),
        reason.chars().take(300).collect::<String>()
    ))
}

/// [`agy_models`] of its output, or what `agy` said when it listed none ("Please sign in…"),
/// in its words: its errors first, its output else.
fn listed_by_agy(out: &str, err: &str) -> Result<Vec<AiModel>, String> {
    let models = agy_models(out);
    let said = [err, out]
        .into_iter()
        .map(|text| without_colors(text).trim().to_string())
        .find(|text| !text.is_empty());
    match said {
        Some(said) if models.is_empty() => Err(format!(
            "Antigravity listed no models: {}",
            said.chars().take(300).collect::<String>()
        )),
        _ => Ok(models),
    }
}

/// `error`, with what the CLI wrote on its errors, which says why better than a parser can.
fn with_what_it_said(error: String, err: &str) -> String {
    let said = without_colors(err);
    match said.trim() {
        "" => error,
        said => format!(
            "{error} It said: {}",
            said.chars().take(300).collect::<String>()
        ),
    }
}

/// The models of `agy models`: a line for each, its name, then after two spaces or more its
/// description (`gemini-4-neon-high   Gemini 4 Neon (High)`). A line of words with single spaces
/// ("Fetching available models..."), a heading in capitals, a word that ends a sentence
/// ("Done.", "Error:") or stands for one ("Done"), or a link (to sign in) is not a model.
fn agy_models(text: &str) -> Vec<AiModel> {
    let mut models: Vec<AiModel> = Vec::new();
    for line in without_colors(text).lines() {
        let line = line.trim();
        let Some(id) = line.split_whitespace().next() else {
            continue;
        };
        let rest = &line[id.len()..];
        let separated = rest.is_empty() || rest.starts_with("  ") || rest.starts_with('\t');
        let named = id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._:/@".contains(c));
        let heading = id.chars().any(|c| c.is_ascii_uppercase())
            && !id.chars().any(|c| c.is_ascii_lowercase());
        let sentence = id.ends_with(['.', ':'])
            || (id.starts_with(|c: char| c.is_ascii_uppercase())
                && id[1..].chars().all(|c| c.is_ascii_lowercase()));
        let link = id.contains("://");
        if separated
            && named
            && !heading
            && !sentence
            && !link
            && !models.iter().any(|model| model.id == id)
        {
            models.push(AiModel::new(id, rest));
        }
    }
    models
}

/// `text` without the terminal's colour codes (`ESC [ … m`), which a CLI may print.
fn without_colors(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            plain.push(c);
            continue;
        }
        if chars.next() == Some('[') {
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        }
    }
    plain
}

/// The models of `codex debug models`, the catalog Codex itself offers: `{"models": [{"slug",
/// "display_name", "visibility", "priority"}]}`, the hidden ones left out, in its order. Codex may
/// print a warning before it, or something after: the catalog is the first JSON object with
/// `models` that starts a line.
fn codex_models(text: &str) -> Result<Vec<AiModel>, String> {
    let value: serde_json::Value = serde_json::from_str(text).or_else(|error| {
        let starts = std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1));
        starts
            .filter(|&at| text[at..].trim_start().starts_with('{'))
            .find_map(|at| {
                serde_json::Deserializer::from_str(&text[at..])
                    .into_iter::<serde_json::Value>()
                    .next()?
                    .ok()
                    .filter(|value| value.get("models").is_some())
            })
            .ok_or_else(|| {
                format!(
                    "Codex CLI (OpenAI) listed its models in a form CtrlGit does not read: {error}"
                )
            })
    })?;
    let mut listed: Vec<(i64, AiModel)> = value
        .get("models")
        .and_then(|models| models.as_array())
        .into_iter()
        .flatten()
        .filter(|model| {
            model
                .get("visibility")
                .and_then(|v| v.as_str())
                .is_none_or(|visibility| visibility == "list")
        })
        .filter_map(|model| {
            let id = model.get("slug")?.as_str()?;
            let label = model
                .get("display_name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let priority = model
                .get("priority")
                .and_then(|v| v.as_i64())
                .unwrap_or(i64::MAX);
            Some((priority, AiModel::new(id, label)))
        })
        .collect();
    listed.sort_by_key(|(priority, _)| *priority);
    Ok(listed.into_iter().map(|(_, model)| model).collect())
}

/// The endpoint without the path of the request that answers, which a saved endpoint may end
/// with: the list is beside it.
fn base_of<'a>(endpoint: &'a str, request: &str) -> &'a str {
    let endpoint = endpoint.trim().trim_end_matches('/');
    endpoint.strip_suffix(request).unwrap_or(endpoint)
}

/// One page of a list: the body read as JSON, or the provider's own words when it refused.
fn get_json(url: &str, headers: &[(&str, &str)]) -> Result<serde_json::Value, String> {
    let (body, status, _) =
        crate::forge::curl_request(url, headers, None, false, LIST_TIMEOUT_SECONDS)?;
    let body = String::from_utf8_lossy(&body);
    let value: Option<serde_json::Value> = serde_json::from_str(&body).ok();
    if let Some(value) = &value
        && let Some(error) = value.get("error").filter(|error| !error.is_null())
    {
        let message = error
            .get("message")
            .and_then(|m| m.as_str())
            .or_else(|| error.as_str())
            .unwrap_or("unknown error");
        return Err(format!(
            "The provider refused the list of models: {message}"
        ));
    }
    if status >= 400 {
        return Err(format!(
            "The provider answered HTTP {status} to the list of models."
        ));
    }
    value.ok_or_else(|| "The provider's list of models is not JSON.".to_string())
}

/// Adds the models of a page to `models`, each once, and gives the cursor of the next page:
/// `None` when there is none, or when it is one already asked (a proxy that ignores it would give
/// the same page until [`MOST_PAGES`]).
fn add_page(
    models: &mut Vec<AiModel>,
    page: Vec<AiModel>,
    next: Option<&str>,
    asked: &mut Vec<String>,
) -> Option<String> {
    for model in page {
        if !models.iter().any(|listed| listed.id == model.id) {
            models.push(model);
        }
    }
    let next = next.filter(|next| !asked.iter().any(|cursor| cursor == next))?;
    asked.push(next.to_string());
    Some(next.to_string())
}

/// The models of the API at the endpoint, page after page.
fn endpoint_models(config: &AiConfig) -> Result<Vec<AiModel>, String> {
    // A provider that needs a key gets here only with one: without, it goes to its CLI.
    let key = config.effective_api_key();
    let endpoint = config.endpoint.as_str();
    match config.provider {
        AiProvider::Ollama => {
            let base = base_of(endpoint, "/api/generate");
            let page = get_json(&format!("{base}/api/tags"), &[])?;
            Ok(ollama_models(&page))
        }
        AiProvider::OpenAi | AiProvider::Custom => {
            let base = base_of(endpoint, "/chat/completions");
            let bearer = format!("Bearer {key}");
            let headers: Vec<(&str, &str)> = if key.is_empty() {
                Vec::new()
            } else {
                vec![("Authorization", bearer.as_str())]
            };
            let page = get_json(&format!("{base}/models"), &headers)?;
            Ok(openai_models(&page))
        }
        AiProvider::Claude => {
            let base = base_of(endpoint, "/messages");
            let headers = [
                ("x-api-key", key.as_str()),
                ("anthropic-version", "2023-06-01"),
            ];
            let (mut models, mut asked) = (Vec::new(), Vec::new());
            let mut after: Option<String> = None;
            for _ in 0..MOST_PAGES {
                let url = match &after {
                    Some(id) => format!("{base}/models?limit=1000&after_id={}", query_value(id)),
                    None => format!("{base}/models?limit=1000"),
                };
                let page = get_json(&url, &headers)?;
                let next = page
                    .get("has_more")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                    .then(|| page.get("last_id").and_then(|v| v.as_str()))
                    .flatten();
                after = add_page(&mut models, anthropic_models(&page), next, &mut asked);
                if after.is_none() {
                    break;
                }
            }
            Ok(models)
        }
        AiProvider::Gemini => {
            let base = endpoint.trim().trim_end_matches('/');
            let headers = [("x-goog-api-key", key.as_str())];
            let (mut models, mut asked) = (Vec::new(), Vec::new());
            let mut token: Option<String> = None;
            for _ in 0..MOST_PAGES {
                let url = match &token {
                    Some(token) => {
                        format!(
                            "{base}/models?pageSize=1000&pageToken={}",
                            query_value(token)
                        )
                    }
                    None => format!("{base}/models?pageSize=1000"),
                };
                let page = get_json(&url, &headers)?;
                let next = page
                    .get("nextPageToken")
                    .and_then(|v| v.as_str())
                    .filter(|token| !token.is_empty());
                token = add_page(&mut models, gemini_models(&page), next, &mut asked);
                if token.is_none() {
                    break;
                }
            }
            Ok(models)
        }
        AiProvider::Antigravity | AiProvider::Copilot => Err(format!(
            "{} has no endpoint: it only runs as a CLI.",
            config.provider.display_name()
        )),
    }
}

/// `value` as it can go in a query string: what a cursor or a page token holds, escaped.
fn query_value(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// The words of a model's name that say it does not write text: OpenAI's list has no field for
/// what a model does (its reference gives `id`, `created`, `object`, `owned_by` and
/// `shutdown_date`), and holds its models of images, voice, transcription, embeddings and
/// moderation beside the others. These are kinds, not names: a new model of text never has one.
const NOT_TEXT: [&str; 13] = [
    "embedding",
    "embed",
    "tts",
    "whisper",
    "transcribe",
    "image",
    "dall",
    "moderation",
    "realtime",
    "audio",
    "live",
    "sora",
    "video",
];

/// Whether a model of an OpenAI-style list writes text, as far as its name tells.
fn writes_text(id: &str) -> bool {
    !id.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| NOT_TEXT.contains(&word))
}

/// The models of `GET /models` of OpenAI and of the servers that speak its API (`{"data":
/// [{"id", "created"}]}`): those that write text, the newest first when the server dates them.
fn openai_models(page: &serde_json::Value) -> Vec<AiModel> {
    let mut models: Vec<(i64, AiModel)> = page
        .get("data")
        .and_then(|data| data.as_array())
        .into_iter()
        .flatten()
        .filter_map(|model| {
            let id = model.get("id")?.as_str()?;
            let created = model.get("created").and_then(|v| v.as_i64()).unwrap_or(0);
            writes_text(id).then(|| (created, AiModel::new(id, "")))
        })
        .collect();
    models.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.id.cmp(&y.id)));
    models.into_iter().map(|(_, model)| model).collect()
}

/// The models of Anthropic's `GET /v1/models` (`{"data": [{"id", "display_name"}], "has_more",
/// "last_id"}`), in its order: the most recent first.
fn anthropic_models(page: &serde_json::Value) -> Vec<AiModel> {
    page.get("data")
        .and_then(|data| data.as_array())
        .into_iter()
        .flatten()
        .filter_map(|model| {
            let id = model.get("id")?.as_str()?;
            let label = model
                .get("display_name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            Some(AiModel::new(id, label))
        })
        .collect()
}

/// The models of Gemini's `models.list` that answer `generateContent`, the request CtrlGit makes,
/// without the `models/` their names start with.
fn gemini_models(page: &serde_json::Value) -> Vec<AiModel> {
    page.get("models")
        .and_then(|models| models.as_array())
        .into_iter()
        .flatten()
        .filter(|model| {
            model
                .get("supportedGenerationMethods")
                .and_then(|methods| methods.as_array())
                .is_some_and(|methods| {
                    methods
                        .iter()
                        .any(|method| method.as_str() == Some("generateContent"))
                })
        })
        .filter_map(|model| {
            let name = model.get("name")?.as_str()?;
            let id = name.strip_prefix("models/").unwrap_or(name);
            let label = model
                .get("displayName")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            Some(AiModel::new(id, label))
        })
        .collect()
}

/// The models of Ollama's `GET /api/tags` (`{"models": [{"name"}]}`): the ones pulled to this
/// computer, and those of Ollama's cloud signed in to.
fn ollama_models(page: &serde_json::Value) -> Vec<AiModel> {
    page.get("models")
        .and_then(|models| models.as_array())
        .into_iter()
        .flatten()
        .filter_map(|model| {
            let id = model.get("name").or_else(|| model.get("model"))?.as_str()?;
            Some(AiModel::new(id, ""))
        })
        .collect()
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;
