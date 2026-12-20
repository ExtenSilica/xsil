//! `xsil try` — submit C to the experiment service and print the result.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use crate::constants::DEFAULT_EXPERIMENT_API;
use crate::registry::RegistryClient;

/// Cycles of both sides, and of the empty call the harness measures on each one.
#[derive(Debug, Deserialize)]
struct Cycles {
    #[serde(rename = "ref")]
    reference: Option<u64>,
    acc: Option<u64>,
    calib: Option<u64>,
    calib_acc: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct Measurement {
    cycles: Option<Cycles>,
}

/// Median clocks in MHz: the core alone, and the core with the extension.
#[derive(Debug, Clone, Copy)]
struct Clocks {
    base: f64,
    ext: f64,
}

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
    core_name: Option<String>,
    result: Option<Measurement>,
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

/// The clocks of the newest publication of an extension, on the NEORV32.
fn parse_clocks(body: &serde_json::Value) -> Option<Clocks> {
    let synthesis = body.get("publications")?.get(0)?.get("synthesis")?;
    let median = |side: &str| {
        synthesis
            .get(side)?
            .get("fmax_mhz")?
            .get("median")?
            .as_f64()
            .filter(|mhz| *mhz > 0.0)
    };
    Some(Clocks {
        base: median("base")?,
        ext: median("ext")?,
    })
}

fn fetch_clocks(http: &reqwest::blocking::Client, base: &str, extension: &str) -> Option<Clocks> {
    let response = http
        .get(format!(
            "{base}/publications/{}",
            urlencoding::encode(extension)
        ))
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    parse_clocks(&response.json().ok()?)
}

/// The measurement as text. The time is the cycles without the empty call over the
/// median clock of each side, as on the extension page. Without clocks, only cycles.
fn result_lines(core: &str, cycles: &Cycles, clocks: Option<Clocks>) -> Vec<String> {
    let (Some(reference), Some(acc)) = (cycles.reference, cycles.acc) else {
        return Vec::new();
    };
    let mut lines = vec![core.to_string()];
    let times = clocks.and_then(|clocks| {
        let empty_ref = cycles.calib?;
        let empty_acc = cycles.calib_acc.unwrap_or(empty_ref);
        Some((
            reference.checked_sub(empty_ref)? as f64 / clocks.base,
            acc.checked_sub(empty_acc)? as f64 / clocks.ext,
        ))
    });
    match times {
        Some((time_ref, time_acc)) => {
            lines.push(format!("reference {reference} cycles, {time_ref:.3} µs"));
            lines.push(format!("extension {acc} cycles, {time_acc:.3} µs"));
            if time_acc > 0.0 {
                lines.push(format!(
                    "gain {:.1}× in time over the xs_ref of your file",
                    time_ref / time_acc
                ));
            }
        }
        None => {
            lines.push(format!("reference {reference} cycles"));
            lines.push(format!("extension {acc} cycles"));
        }
    }
    lines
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
    let _ = &view.link;
    if let Some(cycles) = view.result.as_ref().and_then(|r| r.cycles.as_ref()) {
        let core = view.core_name.as_deref().unwrap_or("NEORV32");
        // The clocks at the top of a publication are those of the NEORV32.
        let clocks = if core == "NEORV32" {
            fetch_clocks(&http, &base, view.extension.as_deref().unwrap_or(extension))
        } else {
            None
        };
        for line in result_lines(core, cycles, clocks) {
            println!("{line}");
        }
    }
    println!("link https://extensilica.com/try/{}", view.id);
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

#[cfg(test)]
mod tests {
    use super::{parse_clocks, result_lines, Clocks, Experiment};

    fn experiment(result: &str) -> Experiment {
        serde_json::from_str(&format!(
            r#"{{"id":"a","status":"done","core_name":"NEORV32","result":{result}}}"#
        ))
        .unwrap()
    }

    fn lines(result: &str, clocks: Option<Clocks>) -> Vec<String> {
        let view = experiment(result);
        result_lines("NEORV32", &view.result.unwrap().cycles.unwrap(), clocks)
    }

    const XPHASOR: &str = r#"{"cycles":{"ref":46024,"acc":19735,"calib":34,"calib_acc":34}}"#;

    #[test]
    fn times_match_the_published_record() {
        let clocks = parse_clocks(&serde_json::json!({"publications": [
            {"synthesis": {"base": {"fmax_mhz": {"median": 81.39}},
                           "ext": {"fmax_mhz": {"median": 79.79}}}}
        ]}));
        assert_eq!(
            lines(XPHASOR, clocks),
            [
                "NEORV32",
                "reference 46024 cycles, 565.057 µs",
                "extension 19735 cycles, 246.911 µs",
                "gain 2.3× in time over the xs_ref of your file",
            ]
        );
    }

    #[test]
    fn without_clocks_only_the_cycles_are_printed() {
        assert!(parse_clocks(&serde_json::json!({"publications": []})).is_none());
        assert_eq!(
            lines(XPHASOR, None),
            ["NEORV32", "reference 46024 cycles", "extension 19735 cycles"]
        );
    }

    #[test]
    fn a_side_without_cycles_prints_nothing() {
        let half = r#"{"cycles":{"ref":46024,"acc":null,"calib":34,"calib_acc":null}}"#;
        assert!(lines(half, None).is_empty());
        assert!(experiment("null").result.is_none());
    }
}
