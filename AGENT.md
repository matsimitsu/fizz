# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

Fizz is a lightweight Rust application for network monitoring and troubleshooting. It performs trace routes to specified servers and logs results to time-denominated JSON files. The application is designed to run on multiple servers for distributed network monitoring, with clients connecting via SSH to fetch and analyze log files.

The architecture uses a simple file-based approach:
- Server: Runs `fizz monitor` to write JSON trace logs to hourly files
- Client: Uses SSH to fetch/tail log files from remote servers for analysis
- Log format: One JSON record per trace with all hops included
- Log rotation: Files are named `traces-YYYYMMDD-HH.jsonl` for easy time-based queries

Fizz is part of the Opilio ecosystem - tools designed for operations teams managing small server herds.

## Development Commands

### Building and Running
- `cargo build` - Build the project
- `cargo run` - Build and run the project
- `cargo check` - Check code without building
- `cargo clippy` - Run the Rust linter for code quality checks
- `cargo fmt` - Format code according to Rust standards

### Testing
- `cargo test` - Run all tests

## Usage

### Monitor Mode
```bash
# Start monitoring with default targets (8.8.8.8, 1.1.1.1)
cargo run -- monitor

# Monitor specific targets with custom interval
# All configuration is now in fizz.toml - no CLI overrides

# Use config file
cargo run -- monitor --config=fizz.toml
```

### Analysis Mode
```bash
# Show top 10 slowest traces from last hour
cargo run -- analyze

# Show top 5 slowest traces from last 30 minutes
cargo run -- analyze --count=5 --since=30m

# Analyze specific time periods
cargo run -- analyze --since=2h    # Last 2 hours  
cargo run -- analyze --since=1d    # Last 1 day
cargo run -- analyze --traces-dir=/var/log/fizz  # Custom traces directory
```

### Log File Analysis
```bash
# Live tail current traces (outside Fizz)
tail -f traces/traces-$(date +%Y%m%d-%H).jsonl

# View traces from specific time
cat traces/traces-20250815-18.jsonl | jq .

# SSH remote monitoring
ssh server "tail -f /var/log/fizz/traces-$(date +%Y%m%d-%H).jsonl"
```

## Project Structure

- `src/main.rs` - Entry point and CLI handling
- `src/monitor.rs` - Core monitoring logic with file logging
- `src/network.rs` - Traceroute execution and parsing
- `src/trace_log.rs` - JSON logging with hourly file rotation
- `src/config.rs` - Configuration management
- `src/cli.rs` - Command line interface definitions
- `Cargo.toml` - Project configuration and dependencies

## Architecture Notes

The application follows a simple file-based architecture:
1. **Monitor**: Runs traceroutes on interval and writes JSON logs to time-denominated files
2. **Networking**: Uses system `traceroute` command for hop discovery
3. **Logging**: Buffered JSON logging with automatic hourly file rotation
4. **No database**: All data stored in structured log files for easy analysis and archival