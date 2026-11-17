//! The arguments that pick the model Claude answers with and how hard it thinks (Settings).

use crate::models::settings::Engine;

/// The arguments that pick the model and how hard it thinks, e.g.
/// `["--model", "claude-sonnet-5-5", "--effort", "high"]`.
pub(super) fn engine_arguments(engine: Engine) -> [String; 4] {
    [
        "--model",
        engine.model.as_str(),
        "--effort",
        engine.effort.as_str(),
    ]
    .map(str::to_string)
}
