use std::{
    collections::HashMap,
    env,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use reqwest::Url;

pub const DEFAULT_MODEL: &str = "gpt-6-luna";

/// Deliberately does not implement Debug. Configuration contains a credential.
#[derive(Clone)]
pub struct Config {
    pub api_key: String,
    pub model: String,
    pub base_url: String,
    pub log_level: Level,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, clap::ValueEnum)]
#[value(rename_all = "UPPER")]
pub enum Level {
    Debug,
    Info,
    Warning,
    Error,
    Critical,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
            Self::Critical => "CRITICAL",
        }
    }
}

impl Config {
    /// Read settings without changing the environment inherited by child processes.
    pub fn load() -> Result<Self> {
        let path = if let Some(path) = env::var_os("VOICEBRIEF_ENV_FILE") {
            Some(expand_home(Path::new(&path)))
        } else {
            env::current_dir()?
                .ancestors()
                .map(|dir| dir.join(".env"))
                .find(|p| p.is_file())
                .or_else(|| {
                    env::home_dir()
                        .map(|dir| dir.join(".config/voicebrief-rs/env"))
                        .filter(|path| path.is_file())
                })
        };
        let mut settings = HashMap::new();
        if let Some(path) = path {
            let entries = dotenvy::from_path_iter(&path)
                .map_err(|_| anyhow::anyhow!("Cannot open environment file {}", path.display()))?;
            for entry in entries {
                let (key, value) =
                    entry.map_err(|_| anyhow::anyhow!("Invalid setting in {}", path.display()))?;
                settings.insert(key, value);
            }
        }
        let get = |name: &str| env::var(name).ok().or_else(|| settings.get(name).cloned());
        let level = get("VOICEBRIEF_LOG_LEVEL").unwrap_or_default();
        const OPENAI: &str = "https://api.openai.com/v1";
        // A discovered .env must never redirect uploads or API credentials.
        // Refuse ambiguous configurations instead of sending to an unintended host.
        let base_url = match env::var("OPENAI_BASE_URL") {
            Ok(value) => value,
            Err(_) => {
                ensure!(
                    settings
                        .get("OPENAI_BASE_URL")
                        .is_none_or(|v| v.trim_end_matches('/') == OPENAI),
                    "Export OPENAI_BASE_URL in the process environment to confirm a custom endpoint."
                );
                OPENAI.into()
            }
        };
        Ok(Self {
            api_key: get("OPENAI_API_KEY").unwrap_or_default(),
            model: get("OPENAI_MODEL")
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| DEFAULT_MODEL.into()),
            base_url,
            log_level: <Level as clap::ValueEnum>::from_str(&level, true).unwrap_or(Level::Info),
        })
    }

    pub(crate) fn endpoint(&self) -> Result<Url> {
        ensure!(
            !self.api_key.trim().is_empty(),
            "OPENAI_API_KEY not set. Set it in the environment or .env file."
        );
        let url = Url::parse(&self.base_url).context("Invalid OPENAI_BASE_URL")?;
        let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if !(url.scheme() == "https" || (local && url.scheme() == "http"))
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            bail!(
                "Use an HTTPS API base URL without credentials or query parameters. HTTP is allowed only on loopback."
            );
        }
        Ok(url)
    }
}

pub fn expand_home(path: &Path) -> PathBuf {
    if let Ok(rest) = path.strip_prefix("~")
        && let Some(home) = env::home_dir()
    {
        return home.join(rest);
    }
    path.to_owned()
}
