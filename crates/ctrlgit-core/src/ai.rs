use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::forge::find_cli_binary;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AiProvider {
    Antigravity,
    #[default]
    Ollama,
    OpenAi,
    Claude,
    Gemini,
    Custom,
}

pub fn is_agy_installed() -> bool {
    static AGY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *AGY.get_or_init(|| find_cli_binary("agy").is_some())
}

pub fn is_claude_installed() -> bool {
    static CLAUDE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CLAUDE.get_or_init(|| find_cli_binary("claude").is_some())
}

pub fn is_gemini_installed() -> bool {
    static GEMINI: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *GEMINI.get_or_init(|| find_cli_binary("gemini").is_some())
}

pub fn is_codex_installed() -> bool {
    static CODEX: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CODEX.get_or_init(|| find_cli_binary("codex").is_some())
}

pub fn is_copilot_installed() -> bool {
    static COPILOT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *COPILOT.get_or_init(|| find_cli_binary("copilot").is_some())
}

pub fn is_ollama_installed() -> bool {
    static OLLAMA: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OLLAMA.get_or_init(|| find_cli_binary("ollama").is_some())
}

/// Detects the best out-of-the-box AI provider available on this machine.
pub fn detect_best_default_provider() -> AiProvider {
    if is_agy_installed() {
        AiProvider::Antigravity
    } else if is_claude_installed() {
        AiProvider::Claude
    } else if is_gemini_installed() {
        AiProvider::Gemini
    } else if is_codex_installed() || is_copilot_installed() {
        AiProvider::OpenAi
    } else {
        AiProvider::Ollama
    }
}

impl AiProvider {
    pub fn all() -> &'static [AiProvider] {
        &[
            AiProvider::Antigravity,
            AiProvider::Claude,
            AiProvider::Gemini,
            AiProvider::OpenAi,
            AiProvider::Ollama,
            AiProvider::Custom,
        ]
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            AiProvider::Antigravity => "Antigravity (Gemini Pro / Claude)",
            AiProvider::Claude => "Anthropic Claude",
            AiProvider::Gemini => "Google Gemini",
            AiProvider::OpenAi => "OpenAI / Copilot Pro",
            AiProvider::Ollama => "Ollama (Local Offline)",
            AiProvider::Custom => "Custom Endpoint / Antigravity / BYOK",
        }
    }

    pub fn default_endpoint(&self) -> &'static str {
        match self {
            AiProvider::Antigravity => "cli://agy",
            AiProvider::Ollama => "http://127.0.0.1:11434",
            AiProvider::OpenAi => "https://api.openai.com/v1",
            AiProvider::Claude => "https://api.anthropic.com/v1",
            AiProvider::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            AiProvider::Custom => "http://127.0.0.1:8000/v1",
        }
    }

    pub fn default_model(&self) -> &'static str {
        match self {
            AiProvider::Antigravity => "gemini-3.8-flash-medium",
            AiProvider::Ollama => "llama3",
            AiProvider::OpenAi => "gpt-4o-mini",
            AiProvider::Claude => "claude-3-5-haiku-20241022",
            AiProvider::Gemini => "gemini-2.5-flash",
            AiProvider::Custom => "default",
        }
    }

    pub fn preset_models(&self) -> &'static [&'static str] {
        match self {
            AiProvider::Antigravity => &[
                "gemini-3.8-flash-medium",
                "gemini-4-argon-medium",
                "claude-sonnet-5-5-medium",
                "claude-opus-5-5-medium",
                "gpt-oss-120b-medium",
            ],
            AiProvider::Claude => &[
                "sonnet",
                "haiku",
                "opus",
                "claude-3-5-haiku-20241022",
                "claude-3-7-sonnet-20250219",
            ],
            AiProvider::Gemini => &[
                "gemini-2.5-flash",
                "gemini-2.5-pro",
                "gemini-2.0-flash",
                "gemini-1.5-pro",
                "gemini-1.5-flash",
            ],
            AiProvider::OpenAi => &[
                "gpt-4o-mini",
                "gpt-4o",
                "o3-mini",
                "gpt-4.5-preview",
            ],
            AiProvider::Ollama => &[
                "llama3",
                "qwen2.5-coder",
                "deepseek-coder",
                "mistral",
            ],
            AiProvider::Custom => &["default"],
        }
    }

    pub fn requires_api_key(&self) -> bool {
        match self {
            AiProvider::Ollama | AiProvider::Antigravity => false,
            AiProvider::OpenAi | AiProvider::Claude | AiProvider::Gemini | AiProvider::Custom => true,
        }
    }

    /// Returns whether a local CLI subscription (`agy`, `claude`, `gemini`, `codex`, `copilot`)
    /// is available for this provider so no manual API key is needed.
    pub fn has_cli_subscription_bridge(&self) -> bool {
        match self {
            AiProvider::Antigravity => is_agy_installed(),
            AiProvider::Claude => is_claude_installed() || is_agy_installed(),
            AiProvider::Gemini => is_agy_installed() || is_gemini_installed(),
            AiProvider::OpenAi => is_codex_installed() || is_copilot_installed(),
            AiProvider::Ollama => is_ollama_installed(),
            AiProvider::Custom => is_agy_installed(),
        }
    }

    pub fn cli_bridge_description(&self) -> Option<&'static str> {
        match self {
            AiProvider::Antigravity if is_agy_installed() => {
                Some("✓ Antigravity CLI ('agy') detected — uses your logged-in Gemini Pro / Claude session automatically (no API key needed)")
            }
            AiProvider::Claude if is_claude_installed() => {
                Some("✓ Claude Code CLI ('claude') detected — uses your Claude Pro / Max subscription automatically when API Key is empty")
            }
            AiProvider::Claude if is_agy_installed() => {
                Some("✓ Antigravity CLI ('agy') detected — uses Claude via Antigravity when API Key is empty")
            }
            AiProvider::Gemini if is_agy_installed() => {
                Some("✓ Antigravity CLI ('agy') detected — uses your Gemini Pro subscription automatically when API Key is empty")
            }
            AiProvider::Gemini if is_gemini_installed() => {
                Some("✓ Gemini CLI ('gemini') detected — uses your Gemini CLI login when API Key is empty")
            }
            AiProvider::OpenAi if is_codex_installed() => {
                Some("✓ Codex CLI ('codex') detected — uses your OpenAI CLI login when API Key is empty")
            }
            AiProvider::OpenAi if is_copilot_installed() => {
                Some("✓ GitHub Copilot CLI ('copilot') detected — uses your Copilot login when API Key is empty")
            }
            _ => None,
        }
    }

    pub fn env_var_key(&self) -> Option<&'static str> {
        match self {
            AiProvider::OpenAi => Some("OPENAI_API_KEY"),
            AiProvider::Claude => Some("ANTHROPIC_API_KEY"),
            AiProvider::Gemini => Some("GEMINI_API_KEY"),
            AiProvider::Custom => Some("AI_API_KEY"),
            AiProvider::Ollama | AiProvider::Antigravity => None,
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
        let provider = detect_best_default_provider();
        Self {
            provider,
            model: provider.default_model().to_string(),
            endpoint: provider.default_endpoint().to_string(),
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
        if let Some(var) = self.provider.env_var_key()
            && let Ok(val) = std::env::var(var)
        {
            let v = val.trim();
            if !v.is_empty() {
                return v.to_string();
            }
        }
        if self.provider == AiProvider::Gemini
            && let Ok(val) = std::env::var("GOOGLE_API_KEY")
        {
            let v = val.trim();
            if !v.is_empty() {
                return v.to_string();
            }
        }
        String::new()
    }

    pub fn sanitize(&mut self) -> bool {
        let mut repaired = false;
        // Auto-migrate legacy untouched default config (OpenAi with empty key or Ollama without ollama installed)
        // when a zero-config local subscription CLI (Antigravity `agy` or Claude Code `claude`) is installed.
        let is_legacy_unconfigured_openai = self.provider == AiProvider::OpenAi
            && self.effective_api_key().is_empty()
            && !is_codex_installed()
            && !is_copilot_installed()
            && (self.model.trim().is_empty() || self.model == "gpt-4o-mini");
        let is_uninstalled_default_ollama = self.provider == AiProvider::Ollama
            && !is_ollama_installed()
            && (self.model.trim().is_empty() || self.model == "llama3" || self.model == "llama3.2");
        if is_legacy_unconfigured_openai || is_uninstalled_default_ollama {
            let best = detect_best_default_provider();
            if best != self.provider && best != AiProvider::Ollama {
                self.provider = best;
                self.model = best.default_model().to_string();
                self.endpoint = best.default_endpoint().to_string();
                repaired = true;
            }
        }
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
        let start = if lines.first().is_some_and(|l| l.starts_with("```")) { 1 } else { 0 };
        let end = if lines.last().is_some_and(|l| l.starts_with("```")) {
            lines.len().saturating_sub(1)
        } else {
            lines.len()
        };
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

pub fn normalize_agy_model(model: Option<&str>) -> &'static str {
    let Some(m) = model.map(str::trim).filter(|m| !m.is_empty() && *m != "default") else {
        return "gemini-3.8-flash-medium";
    };
    let lower = m.to_lowercase();
    match lower.as_str() {
        "gemini-4-argon-medium" => "gemini-4-argon-medium",
        "gemini-4-argon-high" => "gemini-4-argon-high",
        "gemini-4-argon-low" => "gemini-4-argon-low",
        "gemini-3.8-flash-medium" => "gemini-3.8-flash-medium",
        "gemini-3.8-flash-high" => "gemini-3.8-flash-high",
        "gemini-3.8-flash-low" => "gemini-3.8-flash-low",
        "claude-sonnet-5-5-medium" => "claude-sonnet-5-5-medium",
        "claude-sonnet-5-5-high" => "claude-sonnet-5-5-high",
        "claude-sonnet-5-5-low" => "claude-sonnet-5-5-low",
        "claude-opus-5-5-medium" => "claude-opus-5-5-medium",
        "claude-opus-5-5-high" => "claude-opus-5-5-high",
        "claude-opus-5-5-low" => "claude-opus-5-5-low",
        "gpt-oss-120b-medium" => "gpt-oss-120b-medium",
        _ => {
            if lower.contains("opus") {
                if lower.contains("high") { "claude-opus-5-5-high" }
                else if lower.contains("low") { "claude-opus-5-5-low" }
                else { "claude-opus-5-5-medium" }
            } else if lower.contains("sonnet") || lower.contains("claude") || lower.contains("haiku") {
                if lower.contains("high") { "claude-sonnet-5-5-high" }
                else if lower.contains("low") { "claude-sonnet-5-5-low" }
                else { "claude-sonnet-5-5-medium" }
            } else if lower.contains("argon") || lower.contains("pro") {
                if lower.contains("high") { "gemini-4-argon-high" }
                else if lower.contains("low") { "gemini-4-argon-low" }
                else { "gemini-4-argon-medium" }
            } else if lower.contains("gpt") || lower.contains("openai") || lower.contains("oss") {
                "gpt-oss-120b-medium"
            } else {
                if lower.contains("high") { "gemini-3.8-flash-high" }
                else if lower.contains("low") { "gemini-3.8-flash-low" }
                else { "gemini-3.8-flash-medium" }
            }
        }
    }
}

fn run_agy_cli(model: Option<&str>, combined_prompt: &str) -> Result<String, String> {
    let agy_bin = find_cli_binary("agy").ok_or_else(|| {
        "Antigravity CLI ('agy') was not found in PATH or ~/.local/bin.".to_string()
    })?;
    let mut cmd = Command::new(agy_bin);
    crate::git::exec::hide_console_window(&mut cmd);
    cmd.stdin(Stdio::null());
    cmd.arg("--disable-slash-commands");
    let chosen_model = normalize_agy_model(model);
    cmd.args(["--model", chosen_model]);
    cmd.args(["-p", combined_prompt]);

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute 'agy': {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        return Err(if !stderr.is_empty() {
            format!("Antigravity CLI error: {stderr}")
        } else if !stdout.is_empty() {
            format!("Antigravity CLI error: {stdout}")
        } else {
            format!("Antigravity CLI exited with status {:?}", output.status.code())
        });
    }
    if stdout.is_empty() {
        return Err("Antigravity CLI returned an empty response.".to_string());
    }
    Ok(stdout)
}

fn run_claude_cli(model: Option<&str>, combined_prompt: &str) -> Result<String, String> {
    let claude_bin = find_cli_binary("claude").ok_or_else(|| {
        "Claude Code CLI ('claude') was not found in PATH or ~/.local/bin.".to_string()
    })?;
    let mut cmd = Command::new(claude_bin);
    crate::git::exec::hide_console_window(&mut cmd);
    cmd.stdin(Stdio::null());
    cmd.args(["--tools", ""]);
    if let Some(m) = model.map(str::trim).filter(|m| !m.is_empty() && *m != "default") {
        // Map older Anthropic API model IDs to Claude CLI aliases so Claude Pro subscription always accepts them
        let cli_model = if m.contains("haiku") {
            "haiku"
        } else if m.contains("opus") {
            "opus"
        } else if m.contains("sonnet") {
            "sonnet"
        } else {
            m
        };
        cmd.args(["--model", cli_model]);
    }
    cmd.args(["-p", combined_prompt]);

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute 'claude': {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        return Err(if !stderr.is_empty() {
            format!("Claude CLI error: {stderr}")
        } else if !stdout.is_empty() {
            format!("Claude CLI error: {stdout}")
        } else {
            format!("Claude CLI exited with status {:?}", output.status.code())
        });
    }
    if stdout.is_empty() {
        return Err("Claude CLI returned an empty response.".to_string());
    }
    Ok(stdout)
}

fn run_gemini_cli(model: Option<&str>, combined_prompt: &str) -> Result<String, String> {
    let gemini_bin = find_cli_binary("gemini").ok_or_else(|| {
        "Gemini CLI ('gemini') was not found in PATH or ~/.local/bin.".to_string()
    })?;
    let mut cmd = Command::new(gemini_bin);
    crate::git::exec::hide_console_window(&mut cmd);
    cmd.stdin(Stdio::null());
    cmd.env("GEMINI_CLI_TRUST_WORKSPACE", "true");
    cmd.arg("--skip-trust");
    if let Some(m) = model
        .map(str::trim)
        .filter(|m| !m.is_empty() && *m != "default" && !m.contains("argon") && !m.contains("3.8"))
    {
        cmd.args(["-m", m]);
    }
    cmd.args(["-p", combined_prompt]);

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute 'gemini': {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !output.status.success() {
        return Err(if !stderr.is_empty() {
            stderr
        } else {
            format!("Gemini CLI exited with status {:?}", output.status.code())
        });
    }
    if stdout.is_empty() {
        return Err("Gemini CLI returned an empty response.".to_string());
    }
    Ok(stdout)
}

fn run_openai_cli_fallback(combined_prompt: &str) -> Result<String, String> {
    if let Some(codex_bin) = find_cli_binary("codex") {
        let mut cmd = Command::new(codex_bin);
        crate::git::exec::hide_console_window(&mut cmd);
        cmd.stdin(Stdio::null());
        cmd.args(["exec", combined_prompt]);
        if let Ok(output) = cmd.output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !stdout.is_empty() {
                return Ok(stdout);
            }
        }
    }
    if let Some(copilot_bin) = find_cli_binary("copilot") {
        let mut cmd = Command::new(copilot_bin);
        crate::git::exec::hide_console_window(&mut cmd);
        cmd.stdin(Stdio::null());
        cmd.args(["-p", combined_prompt]);
        if let Ok(output) = cmd.output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !stdout.is_empty() {
                return Ok(stdout);
            }
        }
    }
    if is_agy_installed() {
        return run_agy_cli(Some("gemini-3.8-flash-medium"), combined_prompt);
    }
    if is_claude_installed() {
        return run_claude_cli(Some("haiku"), combined_prompt);
    }
    Err("No API key configured for OpenAI and no authenticated CLI bridge found.".to_string())
}

/// Sends request to the configured AI provider and returns the raw output string.
pub fn query_ai(config: &AiConfig, system_prompt: &str, user_prompt: &str) -> Result<String, String> {
    let endpoint = config.endpoint.trim().trim_end_matches('/');
    let key = config.effective_api_key();
    let combined_prompt = format!("{system_prompt}\n\n{user_prompt}");

    match config.provider {
        AiProvider::Antigravity => {
            return run_agy_cli(Some(&config.model), &combined_prompt);
        }
        AiProvider::Claude if key.is_empty() => {
            if is_claude_installed() {
                return run_claude_cli(Some(&config.model), &combined_prompt);
            }
            if is_agy_installed() {
                let agy_model = if config.model.contains("opus") {
                    "claude-opus-5-5-medium"
                } else {
                    "claude-sonnet-5-5-medium"
                };
                return run_agy_cli(Some(agy_model), &combined_prompt);
            }
        }
        AiProvider::Gemini if key.is_empty() => {
            if is_agy_installed() {
                let agy_model = normalize_agy_model(Some(&config.model));
                return run_agy_cli(Some(agy_model), &combined_prompt);
            }
            if is_gemini_installed() {
                return run_gemini_cli(Some(&config.model), &combined_prompt);
            }
        }
        AiProvider::OpenAi if key.is_empty() => {
            if let Ok(resp) = run_openai_cli_fallback(&combined_prompt) {
                return Ok(resp);
            }
        }
        AiProvider::Custom if key.is_empty() && (endpoint.is_empty() || endpoint == "http://127.0.0.1:8000/v1" || endpoint == "cli://agy") => {
            if is_agy_installed() {
                return run_agy_cli(Some(&config.model), &combined_prompt);
            }
            if is_claude_installed() {
                return run_claude_cli(None, &combined_prompt);
            }
        }
        _ => {}
    }

    if config.provider.requires_api_key() && key.is_empty() {
        return Err(format!(
            "Missing API key for provider '{}'. Configure it in Settings > AI Commit Assistant, set {} in your environment, or use Antigravity / Claude CLI.",
            config.provider.display_name(),
            config.provider.env_var_key().unwrap_or("API key")
        ));
    }

    match config.provider {
        AiProvider::Antigravity => run_agy_cli(Some(&config.model), &combined_prompt),
        AiProvider::Ollama => {
            let url = if endpoint.ends_with("/api/generate") {
                endpoint.to_string()
            } else {
                format!("{endpoint}/api/generate")
            };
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
            let api_model = if config.model.contains("argon") || (config.model.contains("pro") && !config.model.starts_with("gemini-")) {
                "gemini-2.5-pro"
            } else if config.model.contains("3.8") || config.model.contains("medium") || (config.model.contains("flash") && !config.model.starts_with("gemini-")) {
                "gemini-2.5-flash"
            } else {
                config.model.as_str()
            };
            let url = format!("{endpoint}/models/{api_model}:generateContent?key={key}");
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
                .and_then(|content| content.get("parts"))
                .and_then(|parts| parts.as_array())
                .and_then(|p| p.first())
                .and_then(|part| part.get("text"))
                .and_then(|t| t.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| format!("Could not extract text from Gemini response: {resp_str}"))
        }
    }
}

fn execute_curl_post(
    url: &str,
    json_payload: &str,
    extra_headers: &[&str],
    timeout_secs: u32,
) -> Result<String, String> {
    let curl_bin = find_cli_binary("curl").unwrap_or_else(|| PathBuf::from("curl"));
    let mut cmd = Command::new(curl_bin);
    crate::git::exec::hide_console_window(&mut cmd);
    cmd.stdin(Stdio::null());
    cmd.args([
        "-sS",
        "-X",
        "POST",
        "--max-time",
        &timeout_secs.to_string(),
        "-H",
        "Content-Type: application/json",
    ]);
    for h in extra_headers {
        cmd.args(["-H", h]);
    }
    cmd.args([url, "-d", json_payload]);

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

/// Generates a commit message from staged changes (or working tree changes if nothing is staged yet) in `repo_root`.
pub fn generate_ai_commit_message_from_repo(repo_root: &str, config: &AiConfig) -> Result<(String, String), String> {
    // 1. Get staged stat & patch first
    let stat_out = Command::new("git")
        .args(["diff", "--cached", "--stat"])
        .current_dir(repo_root)
        .output()
        .map_err(|e| format!("git diff --cached --stat failed: {e}"))?;
    let mut stat_str = String::from_utf8_lossy(&stat_out.stdout).to_string();

    let diff_out = Command::new("git")
        .args(["diff", "--cached", "-U2"])
        .current_dir(repo_root)
        .output()
        .map_err(|e| format!("git diff --cached failed: {e}"))?;
    let mut diff_str = String::from_utf8_lossy(&diff_out.stdout).to_string();

    // 2. If nothing is staged yet, fall back to unstaged working tree changes so the button works immediately
    if stat_str.trim().is_empty() && diff_str.trim().is_empty() {
        if let Ok(wt_stat) = Command::new("git")
            .args(["diff", "--stat"])
            .current_dir(repo_root)
            .output()
        {
            stat_str = String::from_utf8_lossy(&wt_stat.stdout).to_string();
        }
        if let Ok(wt_diff) = Command::new("git")
            .args(["diff", "-U2"])
            .current_dir(repo_root)
            .output()
        {
            diff_str = String::from_utf8_lossy(&wt_diff.stdout).to_string();
        }
        if let Ok(untracked) = Command::new("git")
            .args(["ls-files", "--others", "--exclude-standard"])
            .current_dir(repo_root)
            .output()
        {
            let untracked_str = String::from_utf8_lossy(&untracked.stdout);
            if !untracked_str.trim().is_empty() {
                let list: Vec<&str> = untracked_str.lines().take(25).collect();
                stat_str.push_str(&format!("\nNew untracked files:\n{}\n", list.join("\n")));
            }
        }
    }

    if stat_str.trim().is_empty() && diff_str.trim().is_empty() {
        return Err("No staged or modified changes found in repository.".to_string());
    }

    if diff_str.len() > 12000 {
        let mut end = 12000;
        while end > 0 && !diff_str.is_char_boundary(end) {
            end -= 1;
        }
        diff_str.truncate(end);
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
            assert!(!p.preset_models().is_empty());
        }
        assert!(!AiProvider::Ollama.requires_api_key());
        assert!(!AiProvider::Antigravity.requires_api_key());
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
        assert_eq!(summary2, "fix(parser): resolve buffer overflow");
        assert_eq!(desc2, "Clamp buffer index");
    }

    #[test]
    fn test_normalize_agy_model() {
        assert_eq!(normalize_agy_model(None), "gemini-3.8-flash-medium");
        assert_eq!(normalize_agy_model(Some("")), "gemini-3.8-flash-medium");
        assert_eq!(normalize_agy_model(Some("gemini-3.8-flash-medium")), "gemini-3.8-flash-medium");
        assert_eq!(normalize_agy_model(Some("gemini-4-argon-medium")), "gemini-4-argon-medium");
        assert_eq!(normalize_agy_model(Some("gemini-2.5-flash")), "gemini-3.8-flash-medium");
        assert_eq!(normalize_agy_model(Some("gemini-2.5-pro")), "gemini-4-argon-medium");
        assert_eq!(normalize_agy_model(Some("pro")), "gemini-4-argon-medium");
        assert_eq!(normalize_agy_model(Some("sonnet")), "claude-sonnet-5-5-medium");
        assert_eq!(normalize_agy_model(Some("opus")), "claude-opus-5-5-medium");
        assert_eq!(normalize_agy_model(Some("gpt-4o")), "gpt-oss-120b-medium");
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
