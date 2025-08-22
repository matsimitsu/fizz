use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub use reader::{TraceFilter, TraceLogReader};
pub use writer::TraceLogWriter;

mod reader;
mod writer;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceLogEntry {
    pub trace_id: u64,
    pub target: String,
    pub timestamp: DateTime<Utc>,
    pub completed: bool,
    pub hops: Vec<HopEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HopEntry {
    pub hop_number: u8,
    pub ip: String,
    pub hostname: Option<String>,
    pub latency_ms: f32,
    pub packet_loss: f32,
}
