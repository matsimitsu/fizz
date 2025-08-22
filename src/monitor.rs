use anyhow::Result;
use std::time::Duration;
use tokio::time::interval;
use tracing::{debug, error, info, warn};

use crate::config::{Config, Target};
use crate::network::NetworkProbe;
use crate::trace_log::TraceLogWriter;
use std::sync::Arc;

pub struct Monitor;

impl Monitor {
    pub async fn run(config: Config) -> Result<()> {
        info!(
            "Starting monitoring for targets: {:?}",
            config.targets.hosts
        );
        info!("Interval: {} seconds", config.monitoring.interval_seconds);

        // Create network probe
        let probe = NetworkProbe::new(5000, 30).await?;

        // Create shared trace logger
        let logger = Arc::new(
            TraceLogWriter::new(
                &config.monitoring.traces_dir,
                config.monitoring.retention_hours,
            )
            .await?,
        );

        let mut handles = Vec::new();

        // Start monitoring task for each target
        for target in config.targets.hosts {
            let probe_clone = probe.clone();
            let logger_clone = logger.clone();

            let handle = tokio::spawn(async move {
                Self::monitor_target(
                    target,
                    config.monitoring.interval_seconds,
                    probe_clone,
                    logger_clone,
                )
                .await
            });
            handles.push(handle);
        }

        // Wait for shutdown signal or task completion
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                info!("Received Ctrl+C, initiating graceful shutdown...");
            }
            _ = async {
                // Wait for all tasks to complete
                for handle in handles {
                    if let Err(e) = handle.await {
                        error!("Monitor task failed: {}", e);
                    }
                }
            } => {
                info!("All monitoring tasks completed");
            }
        }

        Ok(())
    }

    async fn monitor_target(
        target: Target,
        interval_seconds: u64,
        probe: NetworkProbe,
        logger: Arc<TraceLogWriter>,
    ) -> Result<()> {
        let target_display = target.hostname.as_ref().unwrap_or(&target.ip);
        info!(
            "Starting monitoring for target: {} ({})",
            target_display, target.ip
        );

        let mut ticker = interval(Duration::from_secs(interval_seconds));

        loop {
            ticker.tick().await;

            // Check if we need to rotate log file
            if let Err(e) = logger.rotate_if_needed().await {
                error!("Failed to rotate log file: {}", e);
            }

            debug!("Starting traceroute to {} ({})", target_display, target.ip);

            match probe.traceroute(&target.ip).await {
                Ok(trace) => {
                    info!(
                        "Completed traceroute to {} ({}) with {} hops (trace_id: {})",
                        target_display,
                        target.ip,
                        trace.hops.len(),
                        trace.trace_id
                    );

                    // Convert to log entry and write to file
                    let log_entry = trace.to_log_entry();
                    if let Err(e) = logger.log_trace(&log_entry).await {
                        error!(
                            "Failed to log trace for {} ({}): {}",
                            target_display, target.ip, e
                        );
                    } else {
                        debug!(
                            "Logged trace {} with {} hops to file",
                            log_entry.trace_id,
                            log_entry.hops.len()
                        );
                    }
                }
                Err(e) => {
                    warn!(
                        "Failed to traceroute to {} ({}): {}",
                        target_display, target.ip, e
                    );

                    // Wait a bit longer before retrying on failure
                    tokio::time::sleep(Duration::from_secs(10)).await;
                }
            }
        }
    }
}
