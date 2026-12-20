//! The list of the models, against a server on 127.0.0.1 ([`crate::test_http`]) and the text of
//! the CLIs: no request reaches a provider.
#![allow(non_snake_case)]

use super::*;
use crate::ai::AiPromptStyle;
use crate::test_http::{Server, answer, header, path_of};

fn settings(provider: AiProvider, endpoint: &str, key: &str) -> AiConfig {
    AiConfig {
        provider,
        model: String::new(),
        endpoint: endpoint.to_string(),
        api_key: key.to_string(),
        prompt_style: AiPromptStyle::ConventionalCommits,
        ..AiConfig::default()
    }
}

fn ids(models: &[AiModel]) -> Vec<&str> {
    models.iter().map(|model| model.id.as_str()).collect()
}

#[test]
fn ai_models__openai_lists_what_writes_text_newest_first_with_its_key() {
    let server = Server::answering(vec![answer(
        200,
        r#"{"object":"list","data":[
            {"id":"gpt-6-luna","object":"model","created":100,"owned_by":"openai"},
            {"id":"text-embedding-3-small","object":"model","created":300,"owned_by":"openai"},
            {"id":"gpt-6.3-astra","object":"model","created":200,"owned_by":"openai"},
            {"id":"gpt-image-2","created":400},{"id":"tts-1","created":1},{"id":"whisper-1","created":1},
            {"id":"gpt-live-1.1","created":500},{"id":"gpt-realtime-2.1-mini","created":500},
            {"id":"omni-moderation-latest","created":1},{"id":"dall-e-3","created":1},
            {"id":"gpt-transcribe","created":1},{"id":"sora-2","created":1},
            {"id":"olive-7b","created":50}
        ]}"#,
    )]);
    // A saved endpoint can be the request's own address: the list is beside it.
    let config = settings(
        AiProvider::OpenAi,
        &format!("{}/v1/chat/completions/", server.base),
        "sk-test",
    );
    let models = list_ai_models(&config).expect("the list");
    assert_eq!(ids(&models), ["gpt-6.3-astra", "gpt-6-luna", "olive-7b"]);
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(path_of(&requests[0]), "/v1/models");
    assert!(requests[0][0].starts_with("GET "), "{:?}", requests[0]);
    assert_eq!(
        header(&requests[0], "Authorization"),
        Some("Bearer sk-test")
    );
}

#[test]
fn ai_models__a_custom_endpoint_is_asked_without_a_key_when_it_has_none() {
    let server = Server::answering(vec![answer(
        200,
        r#"{"object":"list","data":[{"id":"../models/qwen.gguf","object":"model","owned_by":"llamacpp"}]}"#,
    )]);
    let config = settings(AiProvider::Custom, &format!("{}/v1", server.base), "");
    let models = list_ai_models(&config).expect("the list");
    assert_eq!(ids(&models), ["../models/qwen.gguf"]);
    let requests = server.requests();
    assert_eq!(path_of(&requests[0]), "/v1/models");
    // A key in the environment (`AI_API_KEY`, as a developer may have) still goes.
    let bearer = Some(config.effective_api_key())
        .filter(|key| !key.is_empty())
        .map(|key| format!("Bearer {key}"));
    assert_eq!(header(&requests[0], "Authorization"), bearer.as_deref());
}

#[test]
fn ai_models__anthropic_is_read_page_after_page_in_its_order() {
    let server = Server::answering(vec![
        answer(
            200,
            r#"{"data":[{"type":"model","id":"claude-opus-5-5","display_name":"Claude Opus 5.5","created_at":"2026-11-01T00:00:00Z"},
                         {"type":"model","id":"claude-sonnet-5-5","display_name":"Claude Sonnet 5.5"}],
                "has_more":true,"first_id":"claude-opus-5-5","last_id":"claude-sonnet-5-5"}"#,
        ),
        answer(
            200,
            r#"{"data":[{"type":"model","id":"claude-haiku-5-5","display_name":"Claude Haiku 5.5"}],
                "has_more":false,"first_id":"claude-haiku-5-5","last_id":"claude-haiku-5-5"}"#,
        ),
    ]);
    let config = settings(
        AiProvider::Claude,
        &format!("{}/v1/messages", server.base),
        "sk-ant-test",
    );
    let models = list_ai_models(&config).expect("the list");
    assert_eq!(
        ids(&models),
        ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"]
    );
    assert_eq!(models[0].label, "Claude Opus 5.5");
    let requests = server.requests();
    assert_eq!(
        requests.iter().map(|r| path_of(r)).collect::<Vec<_>>(),
        [
            "/v1/models?limit=1000",
            "/v1/models?limit=1000&after_id=claude-sonnet-5-5"
        ]
    );
    for request in &requests {
        assert_eq!(header(request, "x-api-key"), Some("sk-ant-test"));
        assert_eq!(header(request, "anthropic-version"), Some("2023-06-01"));
    }
}

#[test]
fn ai_models__gemini_keeps_what_answers_generate_content_without_the_models_prefix() {
    let server = Server::answering(vec![
        answer(
            200,
            r#"{"models":[
                {"name":"models/gemini-4-neon","displayName":"Gemini 4 Neon","supportedGenerationMethods":["generateContent","countTokens"]},
                {"name":"models/text-embedding-005","supportedGenerationMethods":["embedContent"]}
            ],"nextPageToken":"next/page=="}"#,
        ),
        answer(
            200,
            r#"{"models":[{"name":"models/gemini-flash-latest","displayName":"Gemini Flash Latest","supportedGenerationMethods":["generateContent"]}]}"#,
        ),
    ]);
    let config = settings(
        AiProvider::Gemini,
        &format!("{}/v1beta/", server.base),
        "AIza-test",
    );
    let models = list_ai_models(&config).expect("the list");
    assert_eq!(ids(&models), ["gemini-4-neon", "gemini-flash-latest"]);
    assert_eq!(models[0].label, "Gemini 4 Neon");
    let requests = server.requests();
    assert_eq!(
        requests.iter().map(|r| path_of(r)).collect::<Vec<_>>(),
        [
            "/v1beta/models?pageSize=1000",
            "/v1beta/models?pageSize=1000&pageToken=next%2Fpage%3D%3D"
        ]
    );
    for request in &requests {
        assert_eq!(header(request, "x-goog-api-key"), Some("AIza-test"));
    }
}

#[test]
fn ai_models__ollama_lists_its_models_beside_the_generate_address() {
    let server = Server::answering(vec![answer(
        200,
        r#"{"models":[{"name":"qwen3:8b","model":"qwen3:8b","size":1},{"name":"gpt-oss:120b-cloud","remote_host":"https://ollama.com:443"}]}"#,
    )]);
    let config = settings(
        AiProvider::Ollama,
        &format!("{}/api/generate", server.base),
        "",
    );
    let models = list_ai_models(&config).expect("the list");
    assert_eq!(ids(&models), ["qwen3:8b", "gpt-oss:120b-cloud"]);
    assert_eq!(path_of(&server.requests()[0]), "/api/tags");
}

#[test]
fn ai_models__a_refusal_is_said_in_the_providers_words() {
    let server = Server::answering(vec![
        answer(
            401,
            r#"{"error":{"message":"Incorrect API key provided","type":"invalid_request_error"}}"#,
        ),
        answer(404, ""),
        answer(500, r#"{"error":"model runner has crashed"}"#),
        answer(200, r#"{"models":[{"name":"qwen3:8b"}],"error":null}"#),
    ]);
    let openai = settings(AiProvider::OpenAi, &server.base, "sk-wrong");
    let error = list_ai_models(&openai).expect_err("refused");
    assert!(error.contains("Incorrect API key provided"), "{error}");
    let error = list_ai_models(&openai).expect_err("no list there");
    assert!(error.contains("HTTP 404"), "{error}");
    let ollama = settings(AiProvider::Ollama, &server.base, "");
    let error = list_ai_models(&ollama).expect_err("refused");
    assert!(error.contains("model runner has crashed"), "{error}");
    // `"error": null` beside the list is no refusal.
    let models = list_ai_models(&ollama).expect("the list");
    assert_eq!(ids(&models), ["qwen3:8b"]);
}

/// What `agy models` printed on Matteo's computer on 14/12/2026, behind a line it may print first.
const AGY_MODELS: &str = "Fetching available models...
gemini-4-neon-high             Gemini 4 Neon (High)
gemini-4-neon-xhigh            Gemini 4 Neon (XHigh)
gemini-4-carbon-medium         Gemini 4 Carbon (Medium)
gemini-pro-orchestrator-argon  Orchestrator (Argon)
claude-opus-5-5-low            Claude Opus 5.5 (Low)
claude-sonnet-5-5-high         Claude Sonnet 5.5 (High)

";

#[test]
fn ai_models__antigravity_lists_each_name_of_agy_models_as_it_is() {
    let models = agy_models(AGY_MODELS);
    assert_eq!(
        ids(&models),
        [
            "gemini-4-neon-high",
            "gemini-4-neon-xhigh",
            "gemini-4-carbon-medium",
            "gemini-pro-orchestrator-argon",
            "claude-opus-5-5-low",
            "claude-sonnet-5-5-high"
        ]
    );
    assert_eq!(models[3].label, "Orchestrator (Argon)");
    // A name alone on its line is still a model; an error is not.
    assert_eq!(ids(&agy_models("gemini-5-x\r\n")), ["gemini-5-x"]);
    assert!(agy_models("Error: Please sign in to view available models.").is_empty());
    // Headings, a last word and colours are not models; the names in colour are.
    assert_eq!(
        ids(&agy_models(
            "NAME   DESCRIPTION\n\u{1b}[1mgemini-5-x\u{1b}[0m   Gemini 5\nDone.\nError:  none\n"
        )),
        ["gemini-5-x"]
    );
    // Nothing listed is said in agy's words, not as an empty list.
    let error = listed_by_agy("Error: Please sign in to view available models.\n", "")
        .expect_err("signed out");
    assert!(error.contains("Please sign in"), "{error}");
    // Its reason on stderr, behind a line of progress on its output.
    let error = listed_by_agy("Fetching available models...\n", "Please sign in first.\n")
        .expect_err("signed out");
    assert!(error.ends_with("Please sign in first."), "{error}");
    assert_eq!(listed_by_agy("", "").expect("an empty list"), []);
    let told = with_what_it_said("not JSON".into(), "Not logged in\n");
    assert_eq!(told, "not JSON It said: Not logged in");
}

#[test]
fn ai_models__a_sign_in_with_a_link_is_not_a_list_of_models() {
    let asked = "Sign in to continue:\nhttps://accounts.example.com/o/oauth2/agy\nDone\n";
    assert_eq!(ids(&agy_models(asked)), Vec::<&str>::new());
    let error = listed_by_agy(asked, "").expect_err("signed out");
    assert!(error.contains("Sign in to continue"), "{error}");
    // The list that comes after it is still read.
    assert_eq!(
        ids(&agy_models(&format!(
            "{asked}gemini-5-x   Gemini 5\nauto\n"
        ))),
        ["gemini-5-x", "auto"]
    );
}

#[test]
fn ai_models__codex_is_read_past_what_it_prints_around_its_catalog() {
    let text = "WARNING: proceeding, even though we could not update PATH: {denied}\n\
        {\"models\":[{\"slug\":\"gpt-next\",\"display_name\":\"GPT Next\"}]}\nDone.\n";
    assert_eq!(ids(&codex_models(text).expect("the catalog")), ["gpt-next"]);
    assert!(codex_models("{not json}\n{\"error\":\"x\"}\n").is_err());
}

#[test]
fn ai_models__a_list_whose_cursor_does_not_move_is_asked_once_more_and_not_repeated() {
    let page = |_| {
        answer(
            200,
            r#"{"data":[{"type":"model","id":"claude-opus-5-5"}],"has_more":true,"last_id":"claude-opus-5-5"}"#,
        )
    };
    let server = Server::answering((0..4).map(page).collect());
    let config = settings(
        AiProvider::Claude,
        &format!("{}/v1/messages", server.base),
        "sk-ant-test",
    );
    let models = list_ai_models(&config).expect("the list");
    assert_eq!(ids(&models), ["claude-opus-5-5"]);
    assert_eq!(server.requests().len(), 2);

    let page = |_| {
        answer(
            200,
            r#"{"models":[{"name":"models/gemini-5-x","supportedGenerationMethods":["generateContent"]}],"nextPageToken":"again"}"#,
        )
    };
    let server = Server::answering((0..4).map(page).collect());
    let config = settings(
        AiProvider::Gemini,
        &format!("{}/v1beta", server.base),
        "gemini-test",
    );
    let models = list_ai_models(&config).expect("the list");
    assert_eq!(ids(&models), ["gemini-5-x"]);
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn ai_models__codex_lists_its_catalog_without_the_hidden_ones_in_its_order() {
    let text = r#"{"models":[
        {"slug":"gpt-6.2-sol","display_name":"GPT-6.2-Sol","visibility":"list","priority":2},
        {"slug":"codex-auto-review","display_name":"Codex Auto Review","visibility":"hide","priority":0},
        {"slug":"gpt-6.3-astra","display_name":"GPT-6.3-Astra","visibility":"list","priority":1},
        {"slug":"gpt-next","display_name":"GPT Next"}
    ]}"#;
    let models = codex_models(text).expect("the catalog");
    assert_eq!(ids(&models), ["gpt-6.3-astra", "gpt-6.2-sol", "gpt-next"]);
    assert_eq!(models[0].label, "GPT-6.3-Astra");
    assert!(codex_models("not json").is_err());
}

#[test]
fn ai_models__only_the_clis_with_a_command_that_lists_them_are_asked() {
    assert!(AiRecipient::Endpoint.lists_models());
    assert!(AiRecipient::Cli(AiCli::Antigravity).lists_models());
    assert!(AiRecipient::Cli(AiCli::Codex).lists_models());
    for cli in [AiCli::Claude, AiCli::Gemini, AiCli::Copilot] {
        assert!(!AiRecipient::Cli(cli).lists_models(), "{cli:?}");
    }
}
