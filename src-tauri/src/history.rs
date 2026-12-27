use crate::config::{atomic_write_text, make_unique_tmp_path, rename_with_retry, AppPaths};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
pub struct HistoryPayload {
    pub benchmarks: Vec<Value>,
    pub wifi_checks: Vec<Value>,
}

pub fn load_history(paths: &AppPaths) -> HistoryPayload {
    let benchmarks = fs::read_to_string(&paths.history_json)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();

    let mut wifi_checks = Vec::new();
    if let Ok(f) = fs::File::open(&paths.history_jsonl) {
        for line in BufReader::new(f).lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(obj) = serde_json::from_str::<Value>(trimmed) {
                if obj.get("label").and_then(|v| v.as_str()) == Some("wifi_check") {
                    wifi_checks.push(obj);
                }
            }
        }
    }

    HistoryPayload {
        benchmarks,
        wifi_checks,
    }
}

pub fn append_jsonl(paths: &AppPaths, record: &Value) {
    if let Ok(line) = serde_json::to_string(record) {
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&paths.history_jsonl)
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

fn read_existing_benchmarks_strict(path: &std::path::Path) -> Result<Vec<Value>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut last_err = String::new();
    for attempt in 0..3 {
        match fs::read_to_string(path) {
            Ok(raw) => match serde_json::from_str::<Value>(&raw) {
                Ok(Value::Array(arr)) => return Ok(arr),
                Ok(_) => {
                    return Err(format!(
                        "Refusing to overwrite {}: expected JSON array (record preserved in runs_history.jsonl).",
                        path.display()
                    ));
                }
                Err(e) => {
                    last_err = format!("JSON parse error in {}: {e}", path.display());
                }
            },
            Err(e) => {
                last_err = format!("Could not read {}: {e}", path.display());
            }
        }
        if attempt < 2 {
            std::thread::sleep(Duration::from_millis(60));
        }
    }
    Err(format!(
        "Refusing to overwrite existing history to prevent data loss ({last_err}; new run was appended to runs_history.jsonl)."
    ))
}

pub fn append_benchmark_records(paths: &AppPaths, new_records: &[Value]) -> Result<Option<String>, String> {
    // Always append to durable JSONL first
    for rec in new_records {
        append_jsonl(paths, rec);
    }

    let mut existing = read_existing_benchmarks_strict(&paths.history_json)?;
    existing.extend_from_slice(new_records);

    let json = serde_json::to_string_pretty(&existing).map_err(|e| e.to_string())?;
    atomic_write_text(&paths.history_json, &json).map_err(|e| e.to_string())?;

    // Build union of field names preserving insertion order
    let mut fields: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for r in &existing {
        if let Some(obj) = r.as_object() {
            for k in obj.keys() {
                if seen.insert(k.clone()) {
                    fields.push(k.clone());
                }
            }
        }
    }

    let tmp_csv = make_unique_tmp_path(&paths.history_csv);
    let csv_result = (|| -> Result<(), std::io::Error> {
        let mut wtr = csv::Writer::from_path(&tmp_csv)?;
        wtr.write_record(&fields)?;
        for r in &existing {
            let row: Vec<String> = fields
                .iter()
                .map(|k| match r.get(k) {
                    None | Some(Value::Null) => String::new(),
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                })
                .collect();
            wtr.write_record(&row)?;
        }
        wtr.flush()?;
        drop(wtr);
        rename_with_retry(&tmp_csv, &paths.history_csv)?;
        Ok(())
    })();

    if let Err(err) = csv_result {
        let _ = fs::remove_file(&tmp_csv);
        return Ok(Some(format!(
            "Could not update CSV (file may be open in Excel): {err}"
        )));
    }
    Ok(None)
}
