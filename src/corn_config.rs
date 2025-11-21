use std::{
    fs,
    path::{PathBuf},
};

pub struct Conf {
    pub port: u16,
    pub port_ws: u16,
    pub root_dir: PathBuf,
}

impl Conf {
    /// Load the configuration from `config.toml`.
    pub fn load() -> Self {
        let config = load_config("./assets/config.toml");

        Self {
            port: config.port.unwrap_or(0),
            port_ws: config.port_ws.unwrap_or(0),
            root_dir: config.root_dir.unwrap_or_else(|| PathBuf::from("./")),
        }
    }
}

/// Represents the parsed configuration.
#[derive(Debug, Default)]
struct ParsedConfig {
    port: Option<u16>,
    port_ws: Option<u16>,
    root_dir: Option<PathBuf>,
}

/// Load and parse the `config.toml` file.
fn load_config(config_path: &str) -> ParsedConfig {
    // Read the configuration file or use a default string if it doesn't exist
    let config_str = fs::read_to_string(config_path).unwrap_or_else(|_| {
        String::from("[server]\nport = 0\nport = 1626\nroot_dir = \"./\"")
    });

    let mut parsed_config = ParsedConfig::default();

    for line in config_str.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("port =") {
            if let Some(value) = trimmed.split('=').nth(1) {
                if let Ok(port) = value.trim().parse::<u16>() {
                    parsed_config.port = Some(port);
                }
            }
        } if trimmed.starts_with("port_ws =") {
            if let Some(value) = trimmed.split('=').nth(1) {
                if let Ok(port_ws) = value.trim().parse::<u16>() {
                    parsed_config.port_ws = Some(port_ws);
                }
            }
        } else if trimmed.starts_with("root_dir =") {
            if let Some(value) = trimmed.split('=').nth(1) {
                let dir = value.trim().trim_matches('"').trim();
                parsed_config.root_dir = Some(PathBuf::from(dir));
            }
        }
    }

    parsed_config
}