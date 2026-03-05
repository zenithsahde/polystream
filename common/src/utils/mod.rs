//! PolyStream Common Utilities

use chrono::{DateTime, TimeZone, Utc};
use serde::de::DeserializeOwned;
use std::fs;
use std::path::Path;

use crate::error::{PolyStreamError, Result};

/// Parse an RFC3339 datetime string into UTC.
pub fn parse_datetime_utc(input: &str) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(input)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| PolyStreamError::Validation(format!("invalid datetime: {e}")))
}

/// Convert milliseconds timestamp to UTC datetime.
pub fn from_timestamp_millis(ts: i64) -> Result<DateTime<Utc>> {
    Utc.timestamp_millis_opt(ts)
        .single()
        .ok_or_else(|| PolyStreamError::Validation(format!("invalid timestamp millis: {ts}")))
}

/// Normalize string by trimming and collapsing all whitespace to single spaces.
pub fn normalize_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Return true when string is empty after trim.
pub fn is_blank(input: &str) -> bool {
    input.trim().is_empty()
}

/// Load and deserialize JSON file into target type.
pub fn load_json_file<T, P>(path: P) -> Result<T>
where
    T: DeserializeOwned,
    P: AsRef<Path>,
{
    let content = fs::read_to_string(path)?;
    serde_json::from_str(&content).map_err(PolyStreamError::from)
}

/// Load and deserialize TOML file into target type.
pub fn load_toml_file<T, P>(path: P) -> Result<T>
where
    T: DeserializeOwned,
    P: AsRef<Path>,
{
    let content = fs::read_to_string(path)?;
    toml::from_str(&content).map_err(PolyStreamError::from)
}
