use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::Store;
use crate::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpPermission {
    ReadOnly,
    ReadWrite,
}

/// Réglages de l'intégration Claude Code, relus à chaque appel MCP
/// (une révocation est donc immédiate).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpSettings {
    pub enabled: bool,
    pub permission: McpPermission,
    pub allow_destructive: bool,
    pub last_seen: Option<String>,
    pub client_name: Option<String>,
}

impl Store {
    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn()
            .prepare_cached("SELECT value FROM settings WHERE key = ?1")?
            .query_row([key], |r| r.get(0))
            .optional()?)
    }

    pub fn setting_or(&self, key: &str, default: &str) -> String {
        self.setting(key).ok().flatten().unwrap_or_else(|| default.to_string())
    }

    pub fn setting_bool(&self, key: &str, default: bool) -> bool {
        match self.setting(key).ok().flatten().as_deref() {
            Some("1") | Some("true") => true,
            Some("0") | Some("false") => false,
            _ => default,
        }
    }

    pub fn setting_i64(&self, key: &str, default: i64) -> i64 {
        self.setting(key).ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(default)
    }

    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<()> {
        self.conn().prepare_cached(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        )?
        .execute(params![key, value])?;
        Ok(())
    }

    pub fn set_setting_bool(&mut self, key: &str, v: bool) -> Result<()> {
        self.set_setting(key, if v { "1" } else { "0" })
    }

    pub fn mcp_settings(&self) -> McpSettings {
        McpSettings {
            enabled: self.setting_bool("mcp.enabled", false),
            permission: if self.setting_or("mcp.permission", "read_only") == "read_write" {
                McpPermission::ReadWrite
            } else {
                McpPermission::ReadOnly
            },
            allow_destructive: self.setting_bool("mcp.allow_destructive", false),
            last_seen: self.setting("mcp.last_seen").ok().flatten(),
            client_name: self.setting("mcp.client_name").ok().flatten(),
        }
    }

    pub fn set_mcp_settings(&mut self, s: &McpSettings) -> Result<()> {
        self.set_setting_bool("mcp.enabled", s.enabled)?;
        let p = match s.permission {
            McpPermission::ReadOnly => "read_only",
            McpPermission::ReadWrite => "read_write",
        };
        self.set_setting("mcp.permission", p)?;
        self.set_setting_bool("mcp.allow_destructive", s.allow_destructive)
    }
}
