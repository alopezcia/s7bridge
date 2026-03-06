// src/config.rs
use anyhow::Result;
use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Deserialize, Clone)]
pub struct HttpConfig {
    pub bind: String,
    pub username: String,
    pub password_hash: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct OpcUaConfig {
    pub endpoint: String,
    pub security_mode: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct DatabaseConfig {
    pub path: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct LogConfig {
    pub level: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct AppConfig {
    pub http: HttpConfig,
    pub opcua: OpcUaConfig,
    pub database: DatabaseConfig,
    pub log: LogConfig,
}

pub fn load_config(path: &Path) -> Result<AppConfig> {
    let content = std::fs::read_to_string(path)?;
    let config: AppConfig = toml::from_str(&content)?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;
    fn write_config(content: &str) -> NamedTempFile {
    let mut f = NamedTempFile::new().unwrap();
    write!(f, "{}", content).unwrap();
    f
}

#[test]
fn load_valid_config() {
    let f = write_config(r#"
[http]
bind = "0.0.0.0:8080"
username = "admin"
password_hash = "$2b$12$testhash"
[opcua]
endpoint = "opc.tcp://0.0.0.0:4840/s7bridge"
security_mode = "None"

[database]
path = "/tmp/test.db"
[log]
level = "info"
"#);
    let cfg = load_config(f.path()).unwrap();
    assert_eq!(cfg.http.bind, "0.0.0.0:8080");
    assert_eq!(cfg.opcua.security_mode, "None");
    assert_eq!(cfg.log.level, "info");
    }

    #[test]
    fn missing_file_returns_error() {
        assert!(load_config(Path::new("/no/such/file.toml")).is_err());
    }
}
