use serde::{Deserialize, Serialize};
use std::fmt;

/// Singular deterministic FSM status across all backend entities (Rule 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FsmStatus {
    Disconnected,
    Idle,
    Loading,
    Active,
    Paused,
    Error,
    Terminated,
}

impl fmt::Display for FsmStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Disconnected => "disconnected",
            Self::Idle => "idle",
            Self::Loading => "loading",
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Error => "error",
            Self::Terminated => "terminated",
        };
        f.write_str(s)
    }
}

/// Logs every state transition deterministically as required by VIBE_CODING_RULES Rule 2.
pub fn transition_status(
    entity_id: &str,
    current: &mut FsmStatus,
    next: FsmStatus,
    reason: &str,
) {
    let old = *current;
    if old == next {
        return;
    }
    *current = next;
    tracing::info!(
        entity_id = %entity_id,
        old_status = %old,
        new_status = %next,
        reason = %reason,
        "[FSM] Entity {}: {} -> {} (Reason: {})",
        entity_id,
        old,
        next,
        reason
    );
}
