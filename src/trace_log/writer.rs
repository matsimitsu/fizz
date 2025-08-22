use anyhow::Result;
use chrono::Utc;
use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::debug;

use crate::TraceLogEntry;

pub struct TraceLogWriter {
    writer: Arc<Mutex<BufWriter<std::fs::File>>>,
    current_file_path: Arc<Mutex<String>>,
    log_dir: String,
    retention_hours: Option<u64>,
}

impl TraceLogWriter {
    pub async fn new(log_dir: &str, retention_hours: Option<u64>) -> Result<Self> {
        // Create log directory if it doesn't exist
        std::fs::create_dir_all(log_dir)?;

        // Generate current log file path (time-based)
        let now = Utc::now();
        let file_path = format!("{}/traces-{}.jsonl", log_dir, now.format("%Y%m%d-%H"));

        debug!("Opening trace log file: {}", file_path);

        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file_path)?;

        let writer = Arc::new(Mutex::new(BufWriter::new(file)));

        // Create initial symlink
        let symlink_path = format!("{}/current.jsonl", log_dir);
        let _ = std::fs::remove_file(&symlink_path); // Remove old symlink if exists

        let filename = std::path::Path::new(&file_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("traces-current.jsonl");

        if let Err(e) = std::os::unix::fs::symlink(filename, &symlink_path) {
            debug!("Failed to create initial symlink {}: {}", symlink_path, e);
        } else {
            debug!("Created initial symlink {} -> {}", symlink_path, filename);
        }

        Ok(Self {
            writer,
            current_file_path: Arc::new(Mutex::new(file_path)),
            log_dir: log_dir.to_string(),
            retention_hours,
        })
    }

    pub async fn log_trace(&self, entry: &TraceLogEntry) -> Result<()> {
        let json_line = serde_json::to_string(entry)?;

        let mut writer = self.writer.lock().await;
        writeln!(writer, "{}", json_line)?;
        writer.flush()?;

        let current_path = self.current_file_path.lock().await;
        debug!("Logged trace {} to {}", entry.trace_id, *current_path);
        Ok(())
    }

    pub async fn rotate_if_needed(&self) -> Result<()> {
        let now = Utc::now();
        let expected_path = format!("{}/traces-{}.jsonl", self.log_dir, now.format("%Y%m%d-%H"));

        let mut current_path = self.current_file_path.lock().await;

        if expected_path != *current_path {
            debug!(
                "Rotating log file from {} to {}",
                *current_path, expected_path
            );

            // Flush current writer
            {
                let mut writer = self.writer.lock().await;
                writer.flush()?;
            }

            // Open new file
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&expected_path)?;

            let new_writer = BufWriter::new(file);
            *self.writer.lock().await = new_writer;
            *current_path = expected_path.clone();

            // Update symlink to point to current file
            let symlink_path = format!("{}/current.jsonl", self.log_dir);
            let _ = std::fs::remove_file(&symlink_path); // Remove old symlink if exists

            // Create relative path for symlink
            let filename = std::path::Path::new(&expected_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("traces-current.jsonl");

            if let Err(e) = std::os::unix::fs::symlink(filename, &symlink_path) {
                debug!("Failed to create symlink {}: {}", symlink_path, e);
            } else {
                debug!("Created symlink {} -> {}", symlink_path, filename);
            }

            // Clean up old log files if retention is configured
            if let Some(retention_hours) = self.retention_hours {
                self.cleanup_old_files(retention_hours).await?;
            }
        }

        Ok(())
    }

    async fn cleanup_old_files(&self, retention_hours: u64) -> Result<()> {
        use chrono::{Duration, Utc};
        use std::fs;

        let cutoff_time = Utc::now() - Duration::hours(retention_hours as i64);
        debug!(
            "Cleaning up log files older than {}",
            cutoff_time.format("%Y-%m-%d %H:%M:%S UTC")
        );

        let log_dir_path = std::path::Path::new(&self.log_dir);
        if let Ok(entries) = fs::read_dir(log_dir_path) {
            for entry in entries.flatten() {
                let path = entry.path();

                // Only process files that match our trace log pattern
                if let Some(file_name) = path.file_name().and_then(|n| n.to_str()) {
                    if file_name.starts_with("traces-")
                        && file_name.ends_with(".jsonl")
                        && file_name != "current.jsonl"
                    {
                        // Extract timestamp from filename (format: traces-YYYYMMDD-HH.jsonl)
                        if let Some(timestamp_part) = file_name
                            .strip_prefix("traces-")
                            .and_then(|s| s.strip_suffix(".jsonl"))
                        {
                            if let Ok(file_time) = chrono::NaiveDateTime::parse_from_str(
                                &format!("{}:00:00", timestamp_part),
                                "%Y%m%d-%H:%M:%S",
                            ) {
                                let file_time_utc = file_time.and_utc();

                                if file_time_utc < cutoff_time {
                                    debug!("Removing old log file: {}", path.display());
                                    if let Err(e) = fs::remove_file(&path) {
                                        debug!(
                                            "Failed to remove old log file {}: {}",
                                            path.display(),
                                            e
                                        );
                                    } else {
                                        debug!(
                                            "Successfully removed old log file: {}",
                                            path.display()
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(())
    }
}
