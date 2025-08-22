use anyhow::Result;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::Mutex;
use tracing::{debug, warn};
use uuid::Uuid;

use crate::trace_log::{HopEntry, TraceLogEntry};

#[derive(Debug, Clone)]
pub struct TraceRoute {
    pub trace_id: u64,
    pub target: String,
    pub hops: Vec<HopEntry>,
    pub completed: bool,
    pub started_at: DateTime<Utc>,
}

#[derive(Debug)]
pub struct HopResult {
    pub ip: IpAddr,
    pub hostname: Option<String>,
    pub latency_ms: f32,
    pub hop_number: u8,
    pub ttl_exceeded: bool,
}

fn generate_trace_id() -> u64 {
    Uuid::new_v4().as_u128() as u64
}

impl TraceRoute {
    pub fn to_log_entry(self) -> TraceLogEntry {
        TraceLogEntry {
            trace_id: self.trace_id,
            target: self.target,
            timestamp: self.started_at,
            completed: self.completed,
            hops: self.hops,
        }
    }
}

#[derive(Clone)]
pub struct NetworkProbe {
    timeout: Duration,
    max_hops: u8,
    dns_cache: Arc<Mutex<HashMap<String, (IpAddr, Instant)>>>,
}

impl NetworkProbe {
    pub async fn new(timeout_ms: u64, max_hops: u8) -> Result<Self> {
        Ok(Self {
            timeout: Duration::from_millis(timeout_ms),
            max_hops,
            dns_cache: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub async fn traceroute(&self, target: &str) -> Result<TraceRoute> {
        let trace_id = generate_trace_id();
        let started_at = Utc::now();

        debug!(
            "Starting traceroute to {} with trace_id: {}",
            target, trace_id
        );

        // Resolve target to IP address
        let target_addr = self.resolve_target(target).await?;

        let mut hops = Vec::new();
        let mut reached_target = false;

        // Use system traceroute command for real hop discovery
        debug!(
            "Starting real traceroute to {} with max {} hops",
            target, self.max_hops
        );

        match self.run_system_traceroute(target).await {
            Ok(discovered_hops) => {
                for hop_result in discovered_hops {
                    let hop_entry = HopEntry {
                        hop_number: hop_result.hop_number,
                        ip: if hop_result.ip.to_string() == "255.255.255.255" {
                            "*".to_string()
                        } else {
                            hop_result.ip.to_string()
                        },
                        hostname: hop_result.hostname,
                        latency_ms: hop_result.latency_ms,
                        packet_loss: if hop_result.ip.to_string() == "255.255.255.255" {
                            100.0
                        } else {
                            0.0
                        },
                    };

                    hops.push(hop_entry);

                    // Check if we've reached the target
                    if hop_result.ip == target_addr {
                        reached_target = true;
                        debug!("Reached target {} at hop {}", target, hop_result.hop_number);
                    }
                }
            }
            Err(e) => {
                warn!("Failed to run traceroute to {}: {}", target, e);
                return Err(e);
            }
        }

        if !reached_target && hops.len() == self.max_hops as usize {
            debug!(
                "Traceroute to {} stopped at max_hops ({})",
                target, self.max_hops
            );
        }

        Ok(TraceRoute {
            trace_id,
            target: target.to_string(),
            hops,
            completed: reached_target,
            started_at,
        })
    }

    async fn resolve_target(&self, target: &str) -> Result<IpAddr> {
        // First try to parse as IP address
        if let Ok(ip) = target.parse::<IpAddr>() {
            return Ok(ip);
        }

        // Check cache for hostname
        {
            let cache = self.dns_cache.lock().await;
            if let Some((ip, cached_at)) = cache.get(target) {
                // Cache for 5 minutes
                if cached_at.elapsed() < Duration::from_secs(300) {
                    debug!("Using cached DNS result for {}: {}", target, ip);
                    return Ok(*ip);
                }
            }
        }

        // Otherwise resolve hostname
        debug!("Resolving hostname: {}", target);
        let addresses: Vec<SocketAddr> = tokio::net::lookup_host(format!("{}:0", target))
            .await?
            .collect();

        let ip = addresses
            .into_iter()
            .map(|addr| addr.ip())
            .next()
            .ok_or_else(|| anyhow::anyhow!("Could not resolve target: {}", target))?;

        // Cache the result
        {
            let mut cache = self.dns_cache.lock().await;
            cache.insert(target.to_string(), (ip, Instant::now()));
            debug!("Cached DNS result for {}: {}", target, ip);
        }

        Ok(ip)
    }

    async fn run_system_traceroute(&self, target: &str) -> Result<Vec<HopResult>> {
        debug!("Running system traceroute to {}", target);

        let timeout_secs = (self.timeout.as_millis() / 1000).max(5); // At least 5 seconds

        let mut cmd = Command::new("traceroute");
        cmd.arg("-q")
            .arg("1") // 1 query per hop (faster)
            .arg("-m")
            .arg(self.max_hops.to_string()) // Max hops
            .arg("-w")
            .arg(timeout_secs.to_string()) // Wait time
            .arg(target)
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        debug!(
            "Executing: traceroute -q 1 -m {} -w {} {}",
            self.max_hops, timeout_secs, target
        );

        let mut child = cmd.spawn()?;
        let stdout = child.stdout.take().unwrap();
        let reader = BufReader::new(stdout);
        let mut lines = reader.lines();

        let mut hops = Vec::new();

        while let Some(line) = lines.next_line().await? {
            debug!("Traceroute output: {}", line);

            if let Some(hop_result) = self.parse_traceroute_line(&line) {
                hops.push(hop_result);
            }
        }

        // Wait for the command to complete
        let status = child.wait().await?;
        if !status.success() {
            warn!("Traceroute command failed with status: {}", status);
        }

        debug!("Traceroute completed with {} hops", hops.len());
        Ok(hops)
    }

    fn parse_traceroute_line(&self, line: &str) -> Option<HopResult> {
        // Parse traceroute output lines like:
        // " 1  home (192.168.1.1)  3.368 ms"
        // " 2  178.226.32.1  4.408 ms"
        // " 3  * * *"

        let line = line.trim();
        if line.is_empty() || line.starts_with("traceroute to") {
            return None;
        }

        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 2 {
            return None;
        }

        // Parse hop number
        let hop_number = match parts[0].parse::<u8>() {
            Ok(num) => num,
            Err(_) => return None,
        };

        // Check for timeout (* * *)
        if parts.len() >= 2 && parts[1] == "*" {
            debug!("Timeout at hop {}", hop_number);
            return Some(HopResult {
                ip: "255.255.255.255".parse().unwrap(), // Special IP for timeouts
                hostname: Some("timeout".to_string()),
                latency_ms: 0.0,
                hop_number,
                ttl_exceeded: true,
            });
        }

        // Parse hostname and IP address
        // Format can be:
        // "home (192.168.1.1)" - hostname with IP in parentheses
        // "192.168.1.1" - just IP address

        let mut hostname = None;
        let mut ip = None;

        // Look for IP address in parentheses first
        for i in 1..parts.len() {
            if parts[i].starts_with('(') && parts[i].ends_with(')') {
                let ip_str = &parts[i][1..parts[i].len() - 1];
                if let Ok(parsed_ip) = ip_str.parse::<IpAddr>() {
                    ip = Some(parsed_ip);
                    // The hostname should be the previous part
                    if i > 1 {
                        hostname = Some(parts[i - 1].to_string());
                    }
                    break;
                }
            }
        }

        // If no IP in parentheses, try to parse the second part as IP directly
        if ip.is_none() {
            if let Ok(parsed_ip) = parts[1].parse::<IpAddr>() {
                ip = Some(parsed_ip);
            }
        }

        let ip = match ip {
            Some(addr) => addr,
            None => {
                debug!("Could not parse IP from line: {}", line);
                return None;
            }
        };

        // Parse latency (look for first number followed by "ms")
        // Format: " 1  home (192.168.1.1)  3.432 ms"
        let mut latency_ms = 0.0;
        for i in 2..parts.len() {
            if parts[i].ends_with("ms") {
                let latency_str = parts[i].trim_end_matches("ms");
                if let Ok(latency) = latency_str.parse::<f32>() {
                    latency_ms = latency;
                    break;
                }
            }
            // Also check if current part is a number and next part is "ms"
            if i + 1 < parts.len() && parts[i + 1] == "ms" {
                if let Ok(latency) = parts[i].parse::<f32>() {
                    latency_ms = latency;
                    break;
                }
            }
        }

        debug!(
            "Parsed hop {}: {} {} ({:.1}ms)",
            hop_number,
            ip,
            hostname.as_deref().unwrap_or("no-hostname"),
            latency_ms
        );

        Some(HopResult {
            ip,
            hostname,
            latency_ms,
            hop_number,
            ttl_exceeded: true,
        })
    }
}
