//! `xsil try` — submit C to the experiment service and print the result.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use crate::constants::DEFAULT_EXPERIMENT_API;
use crate::registry::RegistryClient;

#[derive(Debug, Deserialize)]
struct Experiment {
    id: String,
    status: String,
    queue: Option<String>,
    extension: Option<String>,
    mode: Option<String>,
    wall_seconds: Option<f64>,
    sha256: Option<String>,
    hash_note: Option<String>,
    link: Option<String>,
    deadline_seconds: Option<u64>,
    error: Option<String>,
    source: Option<String>,
    #[serde(default)]
    refusals: Vec<String>,
}

fn api_base(flag: Option<&str>) -> String {
    flag.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("XSIL_EXPERIMENT_API")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_EXPERIMENT_API.to_string())
}

fn client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::blocking::Client::new())
}

pub fn run(extension: &str, private: bool, api: Option<&str>, file: &Path) -> Result<()> {
    let token = RegistryClient::stored_token()
        .context("xsil try needs the account token from `xsil login`")?;
    let source = std::fs::read_to_string(file)
        .with_context(|| format!("reading {}", file.display()))?;
    let base = api_base(api).trim_end_matches('/').to_string();
    let mode = if private { "private" } else { "public" };
    let http = client();
    let response = http
        .post(format!("{base}/experiments"))
        .bearer_auth(&token)
        .json(&serde_json::json!({
            "extension": extension,
            "source": source,
            "mode": mode,
        }))
        .send()
        .with_context(|| format!("contacting {base}"))?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().unwrap_or_default();
        if let Ok(parsed) = serde_json::from_str::<Experiment>(&body) {
            if !parsed.refusals.is_empty() {
                for line in &parsed.refusals {
                    eprintln!("{line}");
                }
            }
        }
        bail!("experiment service returned {status}: {body}");
    }
    let created: Experiment = response.json().context("reading the queued experiment")?;
    let deadline = created.deadline_seconds.unwrap_or(600);
    let started = Instant::now();
    let mut view = created;
    while matches!(view.status.as_str(), "queued" | "running")
        && started.elapsed() < Duration::from_secs(deadline + 30)
    {
        thread::sleep(Duration::from_millis(500));
        let response = http
            .get(format!("{base}/experiments/{}", view.id))
            .bearer_auth(&token)
            .send()
            .with_context(|| format!("reading {}", view.id))?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            bail!("experiment {} is not visible to this account", view.id);
        }
        view = response.json().context("reading the experiment")?;
    }
    println!("id {}", view.id);
    println!("status {}", view.status);
    if let Some(queue) = &view.queue {
        println!("queue {queue}");
    }
    if let Some(extension) = &view.extension {
        println!("extension {extension}");
    }
    if let Some(mode) = &view.mode {
        println!("mode {mode}");
    }
    if let Some(seconds) = view.wall_seconds {
        println!("wall_seconds {seconds}");
    }
    if let Some(sha) = &view.sha256 {
        println!("sha256 {sha}");
    }
    if let Some(note) = &view.hash_note {
        println!("{note}");
    }
    if let Some(link) = &view.link {
        println!("link {base}{link}");
    }
    if view.mode.as_deref() == Some("public") && view.source.is_some() {
        println!("source kept");
    }
    if view.status != "done" {
        if let Some(error) = view.error {
            bail!("{error}");
        }
        bail!("experiment finished as {}", view.status);
    }
    Ok(())
}
