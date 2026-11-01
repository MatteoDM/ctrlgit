use serde::{Deserialize, Serialize};
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AiProvider {
    #[default]
    Ollama,
    OpenAi,
    Claude,
    Gemini,
    Custom,
}

impl AiProvider {
    pub fn all() -> &'static [AiProvider] {
        &[
            AiProvider::Ollama,
            AiProvider::OpenAi,
            AiProvider::Claude,
            AiProvider::Gemini,
            AiProvider::Custom,
        ]
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            AiProvider::Ollama => "Ollama (Local Offline)",
            AiProvider::OpenAi => "OpenAI / Copilot Pro",
            AiProvider::Claude => "Anthropic Claude",
            AiProvider::Gemini => "Google Gemini",
            AiProvider::Custom => "Custom Endpoint / Antigravity / BYOK",
        }
    }

    pub fn default_endpoint(&self) -> &'static str {
        match self {
            AiProvider::Ollama => "http://127.0.0.1:11434",
            AiProvider::OpenAi => "https://api.openai.com/v1",
            AiProvider::Claude => "https://api.anthropic.com/v1",
            AiProvider::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            AiProvider::Custom => "http://127.0.0.1:8000/v1",
        }
    }

    pub fn default_model(&self) -> &'static str {
        match self {
            AiProvider::Ollama => "llama3",
            AiProvider::OpenAi => "gpt-4o-mini",
            AiProvider::Claude => "claude-3-5-haiku-20241022",
            AiProvider::Gemini => "gemini-1.5-flash",
            AiProvider::Custom => "default",
        }
    }

    pub fn requires_api_key(&self) -> bool {
        match self {
            AiProvider::Ollama => false,
            AiProvider::OpenAi | AiProvider::Claude | AiProvider::Gemini | AiProvider::Custom => true,
        }
    }

    pub fn env_var_key(&self) -> Option<&'static str> {
        match self {
            AiProvider::OpenAi => Some("OPENAI_API_KEY"),
            AiProvider::Claude => Some("ANTHROPIC_API_KEY"),
            AiProvider::Gemini => Some("GEMINI_API_KEY"),
            AiProvider::Custom => Some("AI_API_KEY"),
            AiProvider::Ollama => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AiPromptStyle {
    #[default]
    ConventionalCommits,
    Standard,
}

impl AiPromptStyle {
    pub fn all() -> &'static [AiPromptStyle] {
        &[AiPromptStyle::ConventionalCommits, AiPromptStyle::Standard]
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            AiPromptStyle::ConventionalCommits => "Conventional Commits (e.g. feat:, fix:, chore:)",
            AiPromptStyle::Standard => "Standard Git Commit (imperative, concise)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AiConfig {
    pub provider: AiProvider,
    pub model: String,
    pub endpoint: String,
    pub api_key: String,
    pub prompt_style: AiPromptStyle,
    pub max_tokens: u32,
    pub temperature: f32,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: AiProvider::Ollama,
            model: "llama3".to_string(),
            endpoint: "http://127.0.0.1:11434".to_string(),
            api_key: String::new(),
            prompt_style: AiPromptStyle::ConventionalCommits,
            max_tokens: 300,
            temperature: 0.2,
        }
    }
}

impl AiConfig {
    pub fn effective_api_key(&self) -> String {
        let trimmed = self.api_key.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
        if let Some(var) = self.provider.env_var_key() {
            if let Ok(val) = std::env::var(var) {
                let v = val.trim();
                if !v.is_empty() {
                    return v.to_string();
                }
            }
        }
        String::new()
    }

    pub fn sanitize(&mut self) -> bool {
        let mut repaired = false;
        if self.model.trim().is_empty() {
            self.model = self.provider.default_model().to_string();
            repaired = true;
        }
        if self.endpoint.trim().is_empty() {
            self.endpoint = self.provider.default_endpoint().to_string();
            repaired = true;
        }
        if self.max_tokens < 50 || self.max_tokens > 4000 {
            self.max_tokens = self.max_tokens.clamp(50, 4000);
            repaired = true;
        }
        if !self.temperature.is_finite() || self.temperature < 0.0 || self.temperature > 2.0 {
            self.temperature = self.temperature.clamp(0.0, 2.0);
            repaired = true;
        }
        repaired
    }
}

/// Builds the system and user prompt based on style and staged diff.
pub fn build_commit_prompt(style: AiPromptStyle, staged_diff: &str) -> (String, String) {
    let system = match style {
        AiPromptStyle::ConventionalCommits => {
            "You are an expert Git commit generator. Analyze the provided git diff and generate a clean commit message following Conventional Commits format (e.g. feat(scope): message, fix:, chore:, refactor:, docs:, test:, perf:). The first line must be a short summary under 72 chars. If detailed explanation is helpful, leave a blank line then list concise bullet points. Output ONLY the raw commit message text, with no markdown code fences, backticks, or other introductory text."
        }
        AiPromptStyle::Standard => {
            "You are an expert Git commit generator. Analyze the provided git diff and generate a clean, concise Git commit message in imperative mood (under 72 chars). If helpful, leave a blank line followed by a brief description. Output ONLY the raw commit message text, with no markdown code fences, backticks, or other introductory text."
        }
    };
    let user = format!("Staged changes:\n\n{}", staged_diff);
    (system.to_string(), user)
}

/// Splits the raw AI response into `(summary, description)`.
pub fn split_commit_message(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    // Strip markdown code fences if model enclosed it
    let clean = if trimmed.starts_with("```") {
        let lines: Vec<&str> = trimmed.lines().collect();
        let start = if lines.first().map_or(false, |l| l.starts_with("```")) { 1 } else { 0 };
        let end = if lines.last().map_or(false, |l| l.starts_with("```")) { lines.len().saturating_sub(1) } else { lines.len() };
        if start < end {
            lines[start..end].join("\n").trim().to_string()
        } else {
            trimmed.to_string()
        }
    } else {
        trimmed.to_string()
    };

    let mut lines = clean.lines();
    let summary = lines.next().unwrap_or("").trim().to_string();
    let description = lines.collect::<Vec<&str>>().join("\n").trim().to_string();
    (summary, description)
}

/// Sends request to the configured AI provider and returns the raw output string.
pub fn query_ai(config: &AiConfig, system_prompt: &str, user_prompt: &str) -> Result<String, String> {
    let endpoint = config.endpoint.trim().trim_end_matches('/');
    let key = config.effective_api_key();

    if config.provider.requires_api_key() && key.is_empty() {
        return Err(format!(
            "Missing API key for provider '{}'. Please configure it in Settings > AI Commit Assistant or set {} in your environment.",
            config.provider.display_name(),
            config.provider.env_var_key().unwrap_or("API key")
        ));
    }

    match config.provider {
        AiProvider::Ollama => {
            let url = if endpoint.ends_with("/api/generate") {
                endpoint.to_string()
            } else {
                format!("{endpoint}/api/generate")
            };
            let combined_prompt = format!("{system_prompt}\n\n{user_prompt}");
            let payload = serde_json::json!({
                "model": config.model,
                "prompt": combined_prompt,
                "stream": false,
                "options": {
                    "temperature": config.temperature,
                    "num_predict": config.max_tokens,
                }
            });
            let payload_str = payload.to_string();
            let resp_str = execute_curl_post(&url, &payload_str, &[], 45)?;
            let v: serde_json::Value = serde_json::from_str(&resp_str)
                .map_err(|e| format!("Invalid JSON from Ollama: {e} (body: {resp_str})"))?;
            if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
                return Err(format!("Ollama error: {err}"));
            }
            v.get("response")
                .and_then(|r| r.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| format!("Missing 'response' field in Ollama output: {resp_str}"))
        }
        AiProvider::OpenAi | AiProvider::Custom => {
            let url = if endpoint.ends_with("/chat/completions") {
                endpoint.to_string()
            } else {
                format!("{endpoint}/chat/completions")
            };
            let payload = serde_json::json!({
                "model": config.model,
                "messages": [
                    {"role": "system", "content": system_prompt},
                    {"role": "user", "content": user_prompt}
                ],
                "max_tokens": config.max_tokens,
                "temperature": config.temperature,
            });
            let payload_str = payload.to_string();
            let auth_header = format!("Authorization: Bearer {key}");
            let headers = if key.is_empty() {
                vec![]
            } else {
                vec![auth_header.as_str()]
            };
            let resp_str = execute_curl_post(&url, &payload_str, &headers, 45)?;
            let v: serde_json::Value = serde_json::from_str(&resp_str)
                .map_err(|e| format!("Invalid JSON from OpenAI/compatible: {e} (body: {resp_str})"))?;
            if let Some(err) = v.get("error") {
                let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("Unknown error");
                return Err(format!("API error: {msg}"));
            }
            v.get("choices")
                .and_then(|c| c.as_array())
                .and_then(|a| a.first())
                .and_then(|choice| choice.get("message"))
                .and_then(|msg| msg.get("content"))
                .and_then(|content| content.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| format!("Could not parse completion choice from API response: {resp_str}"))
        }
        AiProvider::Claude => {
            let url = if endpoint.ends_with("/messages") {
                endpoint.to_string()
            } else {
                format!("{endpoint}/messages")
            };
            let payload = serde_json::json!({
                "model": config.model,
                "max_tokens": config.max_tokens,
                "system": system_prompt,
                "messages": [
                    {"role": "user", "content": user_prompt}
                ]
            });
            let payload_str = payload.to_string();
            let key_header = format!("x-api-key: {key}");
            let headers = [
                key_header.as_str(),
                "anthropic-version: 2023-06-01",
            ];
            let resp_str = execute_curl_post(&url, &payload_str, &headers, 45)?;
            let v: serde_json::Value = serde_json::from_str(&resp_str)
                .map_err(|e| format!("Invalid JSON from Claude: {e} (body: {resp_str})"))?;
            if let Some(err) = v.get("error") {
                let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("Unknown error");
                return Err(format!("Claude API error: {msg}"));
            }
            v.get("content")
                .and_then(|c| c.as_array())
                .and_then(|a| a.first())
                .and_then(|item| item.get("text"))
                .and_then(|t| t.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| format!("Could not extract text from Claude response: {resp_str}"))
        }
        AiProvider::Gemini => {
            let url = format!("{endpoint}/models/{}:generateContent?key={key}", config.model);
            let combined_prompt = format!("{system_prompt}\n\n{user_prompt}");
            let payload = serde_json::json!({
                "contents": [
                    {
                        "parts": [
                            {"text": combined_prompt}
                        ]
                    }
                ],
                "generationConfig": {
                    "maxOutputTokens": config.max_tokens,
                    "temperature": config.temperature,
                }
            });
            let payload_str = payload.to_string();
            let resp_str = execute_curl_post(&url, &payload_str, &[], 45)?;
            let v: serde_json::Value = serde_json::from_str(&resp_str)
                .map_err(|e| format!("Invalid JSON from Gemini: {e} (body: {resp_str})"))?;
            if let Some(err) = v.get("error") {
                let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("Unknown error");
                return Err(format!("Gemini API error: {msg}"));
            }
            v.get("candidates")
                .and_then(|c| c.as_array())
                .and_then(|a| a.first())
                .and_then(|cand| cand.get("content"))
                .and_then(|cont| cont.get("parts"))
                .and_then(|parts| parts.as_array())
                .and_then(|p| p.first())
                .and_then(|item| item.get("text"))
                .and_then(|t| t.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| format!("Could not extract text from Gemini response: {resp_str}"))
        }
    }
}

/// Helper that executes `curl` with a JSON POST payload.
fn execute_curl_post(url: &str, json_payload: &str, extra_headers: &[&str], timeout_secs: u32) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    crate::git::exec::hide_console_window(&mut cmd);
    cmd.args([
        "--silent",
        "--show-error",
        "--location",
        "--max-time",
        &timeout_secs.to_string(),
        "-X",
        "POST",
        url,
        "-H",
        "Content-Type: application/json",
    ]);

    for h in extra_headers {
        cmd.args(["-H", h]);
    }

    cmd.args(["--data-raw", json_payload]);

    let output = cmd.output().map_err(|e| format!("Failed to execute curl: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    if !output.status.success() && stdout.trim().is_empty() {
        return Err(format!("Curl failed with code {:?}: {}", output.status.code(), stderr.trim()));
    }

    Ok(stdout)
}

/// Tests the connection to the configured AI provider.
pub fn test_ai_connection(config: &AiConfig) -> Result<String, String> {
    let (system, user) = ("You are a test assistant.", "Respond with exactly the single word 'OK'.");
    let resp = query_ai(config, system, user)?;
    let clean = resp.trim();
    if clean.is_empty() {
        Err("Received empty response from AI provider".to_string())
    } else {
        Ok(format!("Connected successfully! AI replied: \"{}\"", clean.lines().next().unwrap_or("")))
    }
}

/// Generates a commit message from staged changes in `repo_root`.
pub fn generate_ai_commit_message_from_repo(repo_root: &str, config: &AiConfig) -> Result<(String, String), String> {
    // 1. Get staged stat
    let stat_out = Command::new("git")
        .args(["diff", "--cached", "--stat"])
        .current_dir(repo_root)
        .output()
        .map_err(|e| format!("git diff --cached --stat failed: {e}"))?;
    let stat_str = String::from_utf8_lossy(&stat_out.stdout);

    // 2. Get staged patch (limit size to max ~12 KB to avoid blowing tokens)
    let diff_out = Command::new("git")
        .args(["diff", "--cached", "-U2"])
        .current_dir(repo_root)
        .output()
        .map_err(|e| format!("git diff --cached failed: {e}"))?;
    let mut diff_str = String::from_utf8_lossy(&diff_out.stdout).to_string();

    if stat_str.trim().is_empty() && diff_str.trim().is_empty() {
        return Err("No staged changes found. Please stage changes first (git add).".to_string());
    }

    if diff_str.len() > 12000 {
        diff_str.truncate(12000);
        diff_str.push_str("\n\n[Diff truncated to fit context limit...]\n");
    }

    let combined_diff = format!("File summary:\n{}\n\nPatch:\n{}", stat_str, diff_str);
    let (system, user) = build_commit_prompt(config.prompt_style, &combined_diff);
    let raw = query_ai(config, &system, &user)?;
    Ok(split_commit_message(&raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ai_provider_defaults_and_env_keys() {
        for p in AiProvider::all() {
            assert!(!p.display_name().is_empty());
            assert!(!p.default_endpoint().is_empty());
            assert!(!p.default_model().is_empty());
        }
        assert!(!AiProvider::Ollama.requires_api_key());
        assert!(AiProvider::OpenAi.requires_api_key());
        assert_eq!(AiProvider::OpenAi.env_var_key(), Some("OPENAI_API_KEY"));
        assert_eq!(AiProvider::Claude.env_var_key(), Some("ANTHROPIC_API_KEY"));
        assert_eq!(AiProvider::Gemini.env_var_key(), Some("GEMINI_API_KEY"));
    }

    #[test]
    fn test_ai_config_sanitize() {
        let mut cfg = AiConfig {
            provider: AiProvider::Claude,
            model: "".to_string(),
            endpoint: "".to_string(),
            api_key: "".to_string(),
            prompt_style: AiPromptStyle::ConventionalCommits,
            max_tokens: 10,
            temperature: 5.0,
        };
        assert!(cfg.sanitize());
        assert_eq!(cfg.model, "claude-3-5-haiku-20241022");
        assert_eq!(cfg.endpoint, "https://api.anthropic.com/v1");
        assert_eq!(cfg.max_tokens, 50);
        assert_eq!(cfg.temperature, 2.0);
    }

    #[test]
    fn test_split_commit_message() {
        let raw = "feat(auth): add OAuth2 token refresh\n\n- Support background token refresh\n- Handle network timeouts";
        let (summary, desc) = split_commit_message(raw);
        assert_eq!(summary, "feat(auth): add OAuth2 token refresh");
        assert!(desc.contains("Support background token refresh"));

        // Markdown codeblock wrapped response
        let wrapped = "```\nfix(parser): resolve buffer overflow\n\nClamp buffer index\n```";
        let (summary2, desc2) = split_commit_message(wrapped);
        assert_eq!(summary2, "fix(parser): resolve buffer overflow");
        assert_eq!(desc2, "Clamp buffer index");
    }

    #[test]
    fn test_build_commit_prompt() {
        let (sys_conv, user_conv) = build_commit_prompt(AiPromptStyle::ConventionalCommits, "diff content");
        assert!(sys_conv.contains("Conventional Commits"));
        assert!(user_conv.contains("diff content"));

        let (sys_std, user_std) = build_commit_prompt(AiPromptStyle::Standard, "diff content");
        assert!(sys_std.contains("imperative mood"));
        assert!(user_std.contains("diff content"));
    }
}
