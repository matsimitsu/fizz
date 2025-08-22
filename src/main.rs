use clap::Parser;
use fizz::{Cli, Config};
use tracing::info;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        fizz::cli::Commands::Monitor { config } => {
            // Initialize logging
            tracing_subscriber::fmt::init();

            // Load configuration
            let app_config = if std::path::Path::new(&config).exists() {
                Config::load_from_file(&config)?
            } else {
                info!(
                    "Config file not found, creating default config at {}",
                    config
                );
                let default_config = Config::default();
                default_config.save_to_file(&config)?;
                default_config
            };

            info!("Starting Fizz monitor...");
            info!("Monitoring targets: {:?}", app_config.targets.hosts);
            info!(
                "Interval: {} seconds",
                app_config.monitoring.interval_seconds
            );
            info!("Traces directory: {}", app_config.monitoring.traces_dir);

            // Start monitoring using Monitor
            fizz::monitor::Monitor::run(app_config).await?;
        }

        fizz::cli::Commands::Analyze {
            config,
            target,
            from,
            to,
            duration,
            traces_dir,
        } => {
            // Load configuration
            let app_config = Config::load_from_file(&config)?;

            // Match targets based on pattern
            let matched_targets = if let Some(pattern) = &target {
                app_config.match_targets(pattern)
            } else {
                app_config.targets.hosts.iter().collect()
            };

            if matched_targets.is_empty() {
                println!(
                    "No targets matched the pattern: {:?}",
                    target.unwrap_or_default()
                );
                return Ok(());
            }

            let analyzer = fizz::analyzer::TraceAnalyzer::new(&traces_dir);
            let from_time = from.map(|f| f.into_datetime());
            let to_time = to.map(|t| t.into_datetime());

            // Generate report for each matched target
            for target in matched_targets {
                let target_display = target.hostname.as_ref().unwrap_or(&target.ip);

                match analyzer.generate_mtr_report_for_target(
                    &target.ip,
                    from_time,
                    to_time,
                    duration.as_ref(),
                ) {
                    Ok(report) => {
                        println!(
                            "\n=== MTR Report for {} ({}) ===",
                            target_display, target.ip
                        );
                        if !target.tags.is_empty() {
                            println!("Tags: {}", target.tags.join(", "));
                        }
                        println!("{}", report);
                    }
                    Err(e) => {
                        println!(
                            "Failed to generate MTR report for {} ({}): {}",
                            target_display, target.ip, e
                        );
                    }
                }
            }
        }
    }

    Ok(())
}
