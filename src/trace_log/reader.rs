use anyhow::Result;
use chrono::{DateTime, Duration, TimeZone, Utc};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use tracing::{debug, warn};

use crate::TraceLogEntry;
use crate::argument_parser::DurationArg;

pub struct TraceLogReader {
    log_dir: String,
}

#[derive(Debug, Clone)]
pub struct TraceFilter {
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub duration_filter: Option<DurationArg>,
    pub target_filter: Option<String>,
}

impl TraceLogReader {
    pub fn new(log_dir: &str) -> Self {
        Self {
            log_dir: log_dir.to_string(),
        }
    }

    pub fn read_traces(&self, filter: TraceFilter) -> Result<Vec<TraceLogEntry>> {
        let from_time = filter
            .from
            .unwrap_or_else(|| Utc::now() - Duration::hours(1));
        let to_time = filter.to.unwrap_or_else(Utc::now);

        let files = self.find_relevant_log_files(&from_time)?;
        let mut all_traces = Vec::new();

        for file_path in files {
            match self.read_traces_from_file(&file_path, &from_time, &to_time, &filter) {
                Ok(mut file_traces) => {
                    all_traces.append(&mut file_traces);
                }
                Err(e) => {
                    warn!("Failed to read traces from {}: {}", file_path.display(), e);
                }
            }
        }

        Ok(all_traces)
    }

    fn find_relevant_log_files(&self, cutoff_time: &DateTime<Utc>) -> Result<Vec<PathBuf>> {
        let log_dir = Path::new(&self.log_dir);
        if !log_dir.exists() {
            return Ok(Vec::new());
        }

        let mut relevant_files = Vec::new();

        for entry in fs::read_dir(log_dir)? {
            let entry = entry?;
            let path = entry.path();

            if let Some(file_name) = path.file_name().and_then(|n| n.to_str()) {
                if file_name.starts_with("traces-") && file_name.ends_with(".jsonl") {
                    if let Some(timestamp_part) = file_name
                        .strip_prefix("traces-")
                        .and_then(|s| s.strip_suffix(".jsonl"))
                    {
                        if let Ok(file_time) = self.parse_file_timestamp(timestamp_part) {
                            if file_time >= *cutoff_time - Duration::hours(1) {
                                relevant_files.push(path);
                            }
                        }
                    }
                }
            }
        }

        relevant_files.sort();
        Ok(relevant_files)
    }

    fn parse_file_timestamp(&self, timestamp_part: &str) -> Result<DateTime<Utc>> {
        if timestamp_part.len() == 11 {
            let date_part = &timestamp_part[..8]; // YYYYMMDD
            let hour_part = &timestamp_part[9..]; // HH

            let year = date_part[..4].parse::<i32>()?;
            let month = date_part[4..6].parse::<u32>()?;
            let day = date_part[6..8].parse::<u32>()?;
            let hour = hour_part.parse::<u32>()?;

            Ok(Utc
                .with_ymd_and_hms(year, month, day, hour, 0, 0)
                .single()
                .ok_or_else(|| anyhow::anyhow!("Invalid datetime"))?)
        } else {
            Err(anyhow::anyhow!(
                "Invalid timestamp format: {}",
                timestamp_part
            ))
        }
    }

    fn read_traces_from_file(
        &self,
        file_path: &Path,
        start_time: &DateTime<Utc>,
        end_time: &DateTime<Utc>,
        filter: &TraceFilter,
    ) -> Result<Vec<TraceLogEntry>> {
        debug!("Reading traces from file: {}", file_path.display());
        let file = fs::File::open(file_path)?;
        let reader = BufReader::new(file);
        let mut traces = Vec::new();

        for line in reader.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }

            match serde_json::from_str::<TraceLogEntry>(&line) {
                Ok(trace_entry) => {
                    // Time filter
                    if trace_entry.timestamp < *start_time || trace_entry.timestamp > *end_time {
                        continue;
                    }

                    // Target filter
                    if let Some(ref target) = filter.target_filter {
                        if !trace_entry.target.contains(target) {
                            continue;
                        }
                    }

                    // Duration filter
                    if let Some(ref duration_filter) = filter.duration_filter {
                        let total_latency = trace_entry
                            .hops
                            .iter()
                            .map(|hop| hop.latency_ms)
                            .sum::<f32>();

                        if !duration_filter.matches(total_latency) {
                            continue;
                        }
                    }

                    traces.push(trace_entry);
                }
                Err(e) => {
                    warn!("Failed to parse trace entry: {} (line: {})", e, line);
                }
            }
        }

        Ok(traces)
    }
}
