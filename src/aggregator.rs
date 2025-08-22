use crate::{HopEntry, TraceLogEntry};
use std::collections::HashMap;

pub struct TraceAggregator {
    traces: Vec<TraceLogEntry>,
}

#[derive(Debug, Clone)]
pub struct HopStats {
    pub hop_number: usize,
    pub host: String,
    pub count: usize,
    pub avg_latency: f64,
    pub min_latency: f64,
    pub max_latency: f64,
    pub std_dev: f64,
    pub loss_percentage: f64,
}

#[derive(Debug, Clone)]
pub struct MtrReport {
    pub target: String,
    pub total_traces: usize,
    pub hop_stats: Vec<HopStats>,
}

impl Default for TraceAggregator {
    fn default() -> Self {
        Self::new()
    }
}

impl TraceAggregator {
    pub fn new() -> Self {
        Self { traces: Vec::new() }
    }

    pub fn collect_from_entries(&mut self, trace_entries: Vec<TraceLogEntry>) {
        self.traces.extend(trace_entries);
    }

    pub fn generate_mtr_report(&self) -> Option<MtrReport> {
        if self.traces.is_empty() {
            return None;
        }

        let target = self.traces[0].target.clone();
        let total_traces = self.traces.len();

        // Group hops by hop number
        let mut hop_data: HashMap<usize, Vec<&HopEntry>> = HashMap::new();

        for trace in &self.traces {
            for (i, hop) in trace.hops.iter().enumerate() {
                hop_data.entry(i + 1).or_default().push(hop);
            }
        }

        // Generate hop statistics
        let mut hop_stats = Vec::new();
        let max_hops = hop_data.keys().max().unwrap_or(&0);

        for hop_num in 1..=*max_hops {
            if let Some(hops) = hop_data.get(&hop_num) {
                let latencies: Vec<f64> = hops
                    .iter()
                    .map(|h| h.latency_ms as f64)
                    .filter(|&x| x > 0.0) // Filter out timeout hops
                    .collect();

                let successful_hops: Vec<&&HopEntry> = hops
                    .iter()
                    .filter(|h| {
                        h.hostname
                            .as_ref()
                            .is_some_and(|h| !h.is_empty() && h != "*")
                    })
                    .collect();

                let count = hops.len();
                let loss_percentage = if successful_hops.len() < hops.len() {
                    (hops.len() - successful_hops.len()) as f64 / hops.len() as f64 * 100.0
                } else {
                    0.0
                };

                let (avg_latency, min_latency, max_latency, std_dev) = if !latencies.is_empty() {
                    let avg = latencies.iter().sum::<f64>() / latencies.len() as f64;
                    let min = latencies.iter().cloned().fold(f64::INFINITY, f64::min);
                    let max = latencies.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                    let variance = latencies.iter().map(|&x| (x - avg).powi(2)).sum::<f64>()
                        / latencies.len() as f64;
                    let std_dev = variance.sqrt();
                    (avg, min, max, std_dev)
                } else {
                    (0.0, 0.0, 0.0, 0.0)
                };

                // Get most common hostname for this hop
                let mut hostname_counts: HashMap<String, usize> = HashMap::new();
                for hop in hops {
                    if let Some(ref hostname) = hop.hostname {
                        if !hostname.is_empty() && hostname != "*" {
                            *hostname_counts.entry(hostname.clone()).or_insert(0) += 1;
                        }
                    }
                    // Also count IP addresses if no hostname
                    if hop.hostname.is_none()
                        || hop
                            .hostname
                            .as_ref()
                            .is_none_or(|h| h.is_empty() || h == "*")
                    {
                        *hostname_counts.entry(hop.ip.clone()).or_insert(0) += 1;
                    }
                }

                let host = hostname_counts
                    .iter()
                    .max_by_key(|(_, count)| *count)
                    .map(|(hostname, _)| hostname.clone())
                    .unwrap_or_else(|| format!("hop-{}", hop_num));

                hop_stats.push(HopStats {
                    hop_number: hop_num,
                    host,
                    count,
                    avg_latency,
                    min_latency,
                    max_latency,
                    std_dev,
                    loss_percentage,
                });
            }
        }

        Some(MtrReport {
            target,
            total_traces,
            hop_stats,
        })
    }

    pub fn format_mtr_report(&self) -> String {
        match self.generate_mtr_report() {
            Some(report) => {
                let mut output = String::new();
                output.push_str(&format!("MTR Report for {}\n", report.target));
                output.push_str(&format!(
                    "Total traces analyzed: {}\n\n",
                    report.total_traces
                ));
                output.push_str(
                    "Host                        Loss%   Snt   Avg   Best  Wrst  StDev\n",
                );

                for hop in &report.hop_stats {
                    output.push_str(&format!(
                        "{:2}. {:25} {:5.1}% {:5} {:5.1}ms {:5.1}ms {:5.1}ms {:6.1}ms\n",
                        hop.hop_number,
                        hop.host,
                        hop.loss_percentage,
                        hop.count,
                        hop.avg_latency,
                        hop.min_latency,
                        hop.max_latency,
                        hop.std_dev
                    ));
                }

                output
            }
            None => "No traces found to analyze".to_string(),
        }
    }
}
