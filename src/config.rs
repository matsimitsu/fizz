use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub targets: TargetConfig,
    pub monitoring: MonitoringConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Target {
    pub ip: String,
    pub hostname: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetConfig {
    pub hosts: Vec<Target>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitoringConfig {
    pub interval_seconds: u64,
    pub retention_hours: Option<u64>,
    pub traces_dir: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            targets: TargetConfig {
                hosts: vec![
                    Target {
                        ip: "8.8.8.8".to_string(),
                        hostname: Some("dns.google".to_string()),
                        tags: vec!["dns".to_string(), "google".to_string()],
                    },
                    Target {
                        ip: "1.1.1.1".to_string(),
                        hostname: Some("one.one.one.one".to_string()),
                        tags: vec!["dns".to_string(), "cloudflare".to_string()],
                    },
                ],
            },
            monitoring: MonitoringConfig {
                interval_seconds: 30,
                retention_hours: Some(168), // 7 days default
                traces_dir: "traces".to_string(),
            },
        }
    }
}

impl Config {
    pub fn load_from_file<P: AsRef<Path>>(path: P) -> anyhow::Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let config: Config = toml::from_str(&content)?;
        Ok(config)
    }

    pub fn save_to_file<P: AsRef<Path>>(&self, path: P) -> anyhow::Result<()> {
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    /// Match targets based on wildcard pattern against ip, hostname, and tags
    pub fn match_targets(&self, pattern: &str) -> Vec<&Target> {
        if pattern.is_empty() {
            return self.targets.hosts.iter().collect();
        }

        self.targets
            .hosts
            .iter()
            .filter(|target| {
                // Convert pattern to regex (simple glob to regex conversion)
                let regex_pattern = pattern.replace("*", ".*").replace("?", ".");

                let regex = match regex::Regex::new(&format!("(?i){}", regex_pattern)) {
                    Ok(r) => r,
                    Err(_) => return false,
                };

                // Check IP
                if regex.is_match(&target.ip) {
                    return true;
                }

                // Check hostname
                if let Some(hostname) = &target.hostname {
                    if regex.is_match(hostname) {
                        return true;
                    }
                }

                // Check tags
                target.tags.iter().any(|tag| regex.is_match(tag))
            })
            .collect()
    }
}
