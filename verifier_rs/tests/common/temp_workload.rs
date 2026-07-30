use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use serde_json::Value;

static NEXT_WORKLOAD_ID: AtomicU64 = AtomicU64::new(0);

pub struct TempWorkloadDir {
    path: PathBuf,
}

impl TempWorkloadDir {
    pub fn new(name: &str) -> Result<Self> {
        let path = next_temp_workload_path(name);
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    pub fn from_parts(
        name: &str,
        schema: Value,
        history: Value,
        init: Value,
        final_state: Value,
    ) -> Result<Self> {
        let path = next_temp_workload_path(name);
        fs::create_dir_all(&path)?;
        write_json(path.join("schema.json"), &schema)?;
        write_json(path.join("history.log"), &history)?;
        write_json(path.join("init.json"), &init)?;
        write_json(path.join("final.json"), &final_state)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempWorkloadDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn next_temp_workload_path(name: &str) -> PathBuf {
    let unique = NEXT_WORKLOAD_ID.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "verifier_rs_{name}_{}_{}",
        std::process::id(),
        unique
    ))
}

fn write_json(path: PathBuf, value: &Value) -> Result<()> {
    fs::write(path, serde_json::to_vec_pretty(value)?)?;
    Ok(())
}
