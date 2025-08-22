use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "fizz")]
#[command(about = "A lightweight network monitoring tool for traceroute analysis")]
#[command(version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Start monitoring targets and log traces to files
    Monitor {
        /// Configuration file path
        #[arg(short, long, default_value = "fizz.toml")]
        config: String,
    },
    /// Analyze log files and generate MTR report
    Analyze {
        /// Configuration file path
        #[arg(short, long, default_value = "fizz.toml")]
        config: String,

        /// Target filter with wildcards (e.g., "*google*", "8.8.*", "*dns*")
        #[arg(short, long)]
        target: Option<String>,

        /// Start time for analysis (e.g., "14:00", "yesterday 14:00", "friday 14:00")
        #[arg(long)]
        from: Option<crate::argument_parser::DateTimeArg>,

        /// End time for analysis (e.g., "16:00", "today 16:00")
        #[arg(long)]
        to: Option<crate::argument_parser::DateTimeArg>,

        /// Duration filter (e.g., "100", ">100", "<1s", ">500ms")
        #[arg(long)]
        duration: Option<crate::argument_parser::DurationArg>,

        /// Directory containing trace files
        #[arg(long, default_value = "traces")]
        traces_dir: String,
    },
}
