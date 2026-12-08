use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{app_data_dir, sanitize_ini_part};

const MAX_RECORDS: usize = 40;

#[derive(Debug, Clone)]
pub struct MetricRecord {
    pub ts_ms: u128,
    pub engine: String,
    pub voice: String,
    pub duration_ms: u64,
    pub ok: bool,
    pub cached: bool,
}

pub fn metrics_path() -> PathBuf {
    app_data_dir().join("metrics.log")
}

pub fn append_metric(engine: &str, voice: &str, duration_ms: u64, ok: bool, cached: bool) {
    let dir = app_data_dir();
    let _ = fs::create_dir_all(&dir);
    let ts_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);

    let mut records = read_recent_metrics();
    records.push(MetricRecord {
        ts_ms,
        engine: sanitize_ini_part(engine),
        voice: sanitize_ini_part(voice),
        duration_ms,
        ok,
        cached,
    });
    if records.len() > MAX_RECORDS {
        let drop_n = records.len() - MAX_RECORDS;
        records.drain(0..drop_n);
    }

    let mut out = String::new();
    for r in &records {
        out.push_str(&format!(
            "{}|{}|{}|{}|{}|{}\n",
            r.ts_ms,
            r.engine,
            r.voice,
            r.duration_ms,
            if r.ok { 1 } else { 0 },
            if r.cached { 1 } else { 0 }
        ));
    }
    let _ = fs::write(metrics_path(), out.as_bytes());
}

pub fn read_recent_metrics() -> Vec<MetricRecord> {
    let Ok(text) = fs::read_to_string(metrics_path()) else {
        return Vec::new();
    };
    let mut records = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.trim().split('|').collect();
        if parts.len() < 6 {
            continue;
        }
        let Ok(ts_ms) = parts[0].parse::<u128>() else {
            continue;
        };
        let Ok(duration_ms) = parts[3].parse::<u64>() else {
            continue;
        };
        records.push(MetricRecord {
            ts_ms,
            engine: parts[1].to_string(),
            voice: parts[2].to_string(),
            duration_ms,
            ok: parts[4] == "1",
            cached: parts[5] == "1",
        });
    }
    records
}

pub fn clear_metrics() {
    let _ = fs::remove_file(metrics_path());
}
