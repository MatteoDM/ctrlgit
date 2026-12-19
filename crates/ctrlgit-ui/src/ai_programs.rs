//! The AI's command-line programs (`claude`, `codex`, `copilot`, `gemini`, `agy`): looked for on
//! a thread the first time a page or a button needs to know who answers, never on a frame (a
//! probe per folder of PATH, each one inspected by an antivirus on Windows).

use crate::tool_probe::{Probe, get};
use ctrlgit_core::AiConfig;

/// Whether who answers with these settings is known: at once when no program counts, else once
/// they were looked for. Until then nobody on the window's thread may ask (`AiConfig::route`
/// and the like would look for them there).
pub fn route_known(ctx: &egui::Context, ai: &AiConfig) -> bool {
    !ai.depends_on_programs()
        || ctrlgit_core::ai::programs_looked_for()
        || get(ctx, &Probe::AiPrograms).is_some()
}

/// Why nothing can go for want of a model ([`AiConfig::missing_model`]), `None` while the
/// programs are looked for: what is tried then says it.
pub fn missing_model(ctx: &egui::Context, ai: &AiConfig) -> Option<&'static str> {
    // Most need none, and then nothing is looked for.
    if ai.wants_a_model() && route_known(ctx, ai) {
        ai.missing_model()
    } else {
        None
    }
}
