use anyhow::Result;
use chrono::{DateTime, Utc};

use crate::{TraceAggregator, TraceFilter, TraceLogReader};

pub struct TraceAnalyzer {
    traces_dir: String,
}

impl TraceAnalyzer {
    pub fn new(traces_dir: &str) -> Self {
        Self {
            traces_dir: traces_dir.to_string(),
        }
    }

    pub fn generate_mtr_report(
        &self,
        from: Option<DateTime<Utc>>,
        to: Option<DateTime<Utc>>,
        duration_filter: Option<&crate::argument_parser::DurationArg>,
    ) -> Result<String> {
        let reader = TraceLogReader::new(&self.traces_dir);
        let filter = TraceFilter {
            from,
            to,
            duration_filter: duration_filter.cloned(),
            target_filter: None,
        };

        let trace_entries = reader.read_traces(filter)?;
        let mut aggregator = TraceAggregator::new();
        aggregator.collect_from_entries(trace_entries);

        Ok(aggregator.format_mtr_report())
    }

    pub fn generate_mtr_report_for_target(
        &self,
        target_ip: &str,
        from: Option<DateTime<Utc>>,
        to: Option<DateTime<Utc>>,
        duration_filter: Option<&crate::argument_parser::DurationArg>,
    ) -> Result<String> {
        let reader = TraceLogReader::new(&self.traces_dir);
        let filter = TraceFilter {
            from,
            to,
            duration_filter: duration_filter.cloned(),
            target_filter: Some(target_ip.to_string()),
        };

        let trace_entries = reader.read_traces(filter)?;
        let mut aggregator = TraceAggregator::new();
        aggregator.collect_from_entries(trace_entries);

        Ok(aggregator.format_mtr_report())
    }
}
