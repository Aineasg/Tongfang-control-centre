//! What each step did.

use serde::{Deserialize, Serialize};

// ═══════════════════════════════════════════════════════════════════════════
// Results
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepStatus {
    Ok,
    /// Feature absent, or step disabled in config — not a problem.
    Skipped,
    /// Needs root.
    Denied,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepResult {
    pub name: String,
    pub status: StepStatus,
    pub detail: String,
}

impl StepResult {
    pub fn ok(name: &str, detail: impl Into<String>) -> Self {
        Self { name: name.into(), status: StepStatus::Ok, detail: detail.into() }
    }
    pub fn skipped(name: &str, detail: impl Into<String>) -> Self {
        Self { name: name.into(), status: StepStatus::Skipped, detail: detail.into() }
    }
    pub fn denied(name: &str, detail: impl Into<String>) -> Self {
        Self { name: name.into(), status: StepStatus::Denied, detail: detail.into() }
    }
    pub fn failed(name: &str, detail: impl Into<String>) -> Self {
        Self { name: name.into(), status: StepStatus::Failed, detail: detail.into() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Report {
    pub steps: Vec<StepResult>,
}

impl Report {
    pub fn count(&self, status: StepStatus) -> usize {
        self.steps.iter().filter(|s| s.status == status).count()
    }
    /// True if anything failed purely for lack of privileges — the signal for
    /// the UI to offer "retry as root" rather than "something broke".
    pub fn needs_root(&self) -> bool {
        self.count(StepStatus::Denied) > 0
    }
    pub fn summary(&self) -> String {
        format!(
            "{} applied, {} skipped, {} denied, {} failed",
            self.count(StepStatus::Ok),
            self.count(StepStatus::Skipped),
            self.count(StepStatus::Denied),
            self.count(StepStatus::Failed),
        )
    }
}
