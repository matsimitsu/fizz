# Fizz

Fizz is a lightweight Rust application for network monitoring and troubleshooting. It performs trace routes to specified targets and logs results to time-denominated JSON files.

## Features

- **Rich target configuration**: Define targets with IP, hostname, and tags
- **Wildcard filtering**: Analyze specific targets using patterns like `*google*` or `8.8.*`
- **Time-based analysis**: Query traces by time periods (e.g., last 2 hours, yesterday)
- **Automatic log rotation**: Hourly trace files with configurable retention
- **MTR-style reports**: Generate aggregated network performance reports per target

## Quick Start

```bash
# Install
cargo build --release

# Start monitoring (uses fizz.toml config)
cargo run -- monitor

# Analyze all targets from last hour
cargo run -- analyze --from="14:00" --to="15:00"

# Analyze specific targets
cargo run -- analyze --target="*google*" --from="14:00" --to="15:00"
```

## Configuration

Fizz uses a `fizz.toml` configuration file:

```toml
[[targets.hosts]]
ip = "8.8.8.8"
hostname = "dns.google"
tags = ["dns", "google"]

[[targets.hosts]]
ip = "1.1.1.1"
hostname = "one.one.one.one"
tags = ["dns", "cloudflare"]

[monitoring]
interval_seconds = 30
retention_hours = 168  # 7 days
traces_dir = "traces"
```

## Usage

### Monitor Mode
```bash
# Start monitoring with default config
cargo run -- monitor

# Use custom config file
cargo run -- monitor --config=custom.toml
```

### Analysis Mode
```bash
# Analyze all targets from last hour
cargo run -- analyze

# Analyze specific targets with wildcards
cargo run -- analyze --target="*dns*"
cargo run -- analyze --target="8.8.*"
cargo run -- analyze --target="*google*"

# Time-based analysis
cargo run -- analyze --from="14:00" --to="15:00"
cargo run -- analyze --target="*cloudflare*" --from="yesterday 14:00"
```
