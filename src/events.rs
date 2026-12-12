use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    Pending,
    InProgress,
    Completed,
    Failed,
}

impl ToolStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ToolStatus::Pending => "pending",
            ToolStatus::InProgress => "in_progress",
            ToolStatus::Completed => "completed",
            ToolStatus::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ToolLocation {
    pub path: String,
    pub line: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct EventDiff {
    pub path: String,
    pub old_text: Option<String>,
    pub new_text: String,
}

#[derive(Debug, Clone)]
pub enum AgentEvent {
    TurnStarted {
        model: String,
        thinking: String,
    },
    Text {
        text: String,
        message_id: String,
    },
    Thinking {
        text: String,
        message_id: String,
    },
    ToolCall {
        id: String,
        name: String,
        title: String,
        kind: String,
        input: Value,
        locations: Vec<ToolLocation>,
    },
    ToolUpdate {
        id: String,
        status: ToolStatus,
        content: Option<String>,
        locations: Vec<ToolLocation>,
        diff: Option<EventDiff>,
    },
    Usage {
        used: u64,
        size: u64,
    },
    TokenUsage {
        input: u64,
        output: u64,
        cost: f64,
    },
    CompactionStarted {
        reason: String,
        tokens_before: u64,
    },
    CompactionFinished {
        tokens_before: u64,
        tokens_after: u64,
        summary_chars: usize,
    },
    TurnFinished {
        stop_reason: String,
    },
    Error {
        code: String,
        message: String,
        retryable: bool,
    },
}

pub trait EventSink: Send + Sync {
    fn emit(&self, event: AgentEvent);
}

pub struct NoopSink;

impl EventSink for NoopSink {
    fn emit(&self, _event: AgentEvent) {}
}
