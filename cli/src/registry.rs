use anyhow::{bail, Context, Result};
use colored::*;
use reqwest::blocking::Client;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;

use crate::types::{
    ApiTokenRow, ImplementationRequest, Manifest, OpcodeCheckRequest, OpcodeCheckResponse,
    PackageConflictsResponse, RegistryPackage, ResolveArtifactsResponse, UserProfile,
};

fn b64(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        let n = ((data[i] as u32) << 16) | ((data[i + 1] as u32) << 8) | data[i + 2] as u32;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(TABLE[((n >> 6) & 63) as usize] as char);
        out.push(TABLE[(n & 63) as usize] as char);
        i += 3;
    }
    if i < data.len() {
        let mut n = (data[i] as u32) << 16;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        if i + 1 < data.len() {
            n |= (data[i + 1] as u32) << 8;
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
            out.push('=');
        } else {
            out.push(TABLE[((n >> 12) & 63) as usize] as char);
            out.push('=');
            out.push('=');
        }
    }
    out
}

/// Best-effort local hostname, used as the default label when `xsil login`
/// creates a new ApiToken on the registry. Avoids pulling a new crate by
/// reading the usual platform sources in order of reliability.
fn local_hostname() -> String {
    if let Ok(h) = std::env::var("HOSTNAME") {
        let h = h.trim();
        if !h.is_empty() {
            return h.to_string();
        }
    }
    if let Ok(s) = std::fs::read_to_string("/etc/hostname") {
        let h = s.trim();
        if !h.is_empty() {
            return h.to_string();
        }
    }
    if let Ok(out) = std::process::Command::new("hostname").output() {
        if out.status.success() {
            let h = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !h.is_empty() {
                return h;
            }
        }
    }
    "device".to_string()
}

/// Default token label for `xsil login` — distinguishes CLI sessions from
/// browser sessions in the `/dashboard/tokens` UI.
pub fn default_cli_token_name() -> String {
    format!("xsil-cli @ {}", local_hostname())
}

// ── Config ────────────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize, serde::Deserialize, Default)]
struct Config {
    registry: Option<String>,
    token: Option<String>,
}

fn config_path() -> PathBuf {
    let home = directories::UserDirs::new()
        .map(|u| u.home_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(crate::constants::CONFIG_RELATIVE_PATH)
}

fn load_config() -> Config {
    let path = config_path();
    if path.exists() {
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<Config>(&content) {
                return cfg;
            }
        }
    }
    Config::default()
}

fn save_config(cfg: &Config) -> Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(cfg)?)?;
    Ok(())
}

// ── Client ────────────────────────────────────────────────────────────────────

pub struct RegistryClient {
    base_url: String,
    client: Client,
}

impl RegistryClient {
    pub fn new(base_url: &str) -> Self {
        let client = Client::builder()
            .no_gzip()
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            base_url: base_url.to_string(),
            client,
        }
    }

    /// Build a client from the stored config, falling back to `$XSIL_REGISTRY`
    /// and then to the default registry URL baked into the binary.
    pub fn from_config() -> Self {
        let cfg = load_config();
        let url = cfg
            .registry
            .or_else(|| std::env::var("XSIL_REGISTRY").ok())
            .unwrap_or_else(|| crate::constants::DEFAULT_REGISTRY.to_string());
        Self::new(&url)
    }

    fn load_token(&self) -> Option<String> {
        load_config().token
    }

    /// Token stored by `xsil login`. Callers that talk to the experiment
    /// service use the same account token. The value is not printed.
    pub fn stored_token() -> Option<String> {
        load_config().token.filter(|t| !t.is_empty())
    }

    fn auth_header(&self) -> Option<String> {
        self.load_token().map(|t| format!("Bearer {}", t))
    }

    fn dependency_key(name: &str, version: &str, platform: &str, sha256: &str) -> String {
        let sha = sha256
            .trim()
            .trim_start_matches("sha256:")
            .trim_start_matches("sha256-")
            .to_ascii_lowercase();
        format!(
            "{}::{}::{}::{}",
            name.trim(),
            version.trim(),
            platform.trim(),
            sha
        )
    }

    // ── Auth endpoints ────────────────────────────────────────────────────────

    /// Interactive login: prompts for email + password, calls POST /auth/login
    /// with a token name derived from the hostname (or the caller's override),
    /// and stores the returned token in the config file.
    ///
    /// `name_override` lets `xsil login --name "ci-runner"` mint a token with a
    /// custom label so the user can recognise it in `/dashboard/tokens`. When
    /// `None`, we default to `xsil-cli @ <hostname>`.
    pub fn login(&self, name_override: Option<&str>) -> Result<()> {
        print!("Email: ");
        std::io::stdout().flush()?;
        let mut email = String::new();
        std::io::stdin().read_line(&mut email)?;
        let email = email.trim().to_string();

        print!("Password: ");
        std::io::stdout().flush()?;
        // Read password without echoing it to the terminal.
        let password = rpassword::read_password().context("Failed to read password")?;

        let token_name = name_override
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(default_cli_token_name);

        let body = serde_json::json!({
            "email": email,
            "password": password,
            "name": token_name,
        });
        let resp = self
            .client
            .post(format!("{}/auth/login", self.base_url))
            .json(&body)
            .send()
            .context("Failed to reach the registry")?;

        let status = resp.status();
        let json: serde_json::Value = resp.json().context("Invalid response from registry")?;

        if !status.is_success() {
            bail!(
                "Login failed: {}",
                json.get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown error")
            );
        }

        let token = json
            .get("token")
            .and_then(|v| v.as_str())
            .context("No token in login response")?
            .to_string();

        let username = json
            .pointer("/user/username")
            .and_then(|v| v.as_str())
            .unwrap_or("(unknown)");

        let mut cfg = load_config();
        cfg.token = Some(token);
        save_config(&cfg)?;

        println!(
            "{} Logged in as {} (token: {}).",
            "✔".green(),
            username.bold(),
            token_name.dimmed()
        );
        Ok(())
    }

    /// Call POST /auth/logout to invalidate the current token, then clear it locally.
    pub fn logout(&self) -> Result<()> {
        let token = self.load_token().context("Not logged in. Nothing to do.")?;

        let resp = self
            .client
            .post(format!("{}/auth/logout", self.base_url))
            .header("Authorization", format!("Bearer {}", token))
            .send()
            .context("Failed to reach the registry")?;

        if !resp.status().is_success() {
            // Token may already be invalid; still clear it locally.
            eprintln!(
                "{} Registry returned {}; clearing token anyway.",
                "!".yellow(),
                resp.status()
            );
        }

        let mut cfg = load_config();
        cfg.token = None;
        save_config(&cfg)?;

        println!("{} Logged out.", "✔".green());
        Ok(())
    }

    /// Call GET /auth/me/tokens and return the user's full token list (live + revoked, newest first).
    pub fn list_tokens(&self) -> Result<Vec<ApiTokenRow>> {
        let auth = self
            .auth_header()
            .context("Not logged in. Run `xsil login` first.")?;

        let resp = self
            .client
            .get(format!("{}/auth/me/tokens", self.base_url))
            .header("Authorization", auth)
            .send()
            .context("Failed to reach the registry")?;

        let status = resp.status();
        let json: serde_json::Value = resp.json().context("Invalid response")?;

        if !status.is_success() {
            bail!(
                "{}",
                json.get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Failed to list tokens")
            );
        }

        let tokens = json
            .get("tokens")
            .cloned()
            .context("Missing `tokens` array in response")?;
        let rows: Vec<ApiTokenRow> =
            serde_json::from_value(tokens).context("Failed to parse tokens array")?;
        Ok(rows)
    }

    /// Call POST /auth/me/tokens with a name. Returns the raw token (shown ONCE)
    /// alongside the persisted row's metadata.
    pub fn create_token(&self, name: &str) -> Result<(String, ApiTokenRow)> {
        let auth = self
            .auth_header()
            .context("Not logged in. Run `xsil login` first.")?;

        let body = serde_json::json!({ "name": name });
        let resp = self
            .client
            .post(format!("{}/auth/me/tokens", self.base_url))
            .header("Authorization", auth)
            .json(&body)
            .send()
            .context("Failed to reach the registry")?;

        let status = resp.status();
        let json: serde_json::Value = resp.json().context("Invalid response")?;

        if !status.is_success() {
            bail!(
                "{}",
                json.get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Failed to create token")
            );
        }

        let raw = json
            .get("token")
            .and_then(|v| v.as_str())
            .context("Missing `token` (raw) in response")?
            .to_string();
        let row: ApiTokenRow = serde_json::from_value(
            json.get("apiToken")
                .cloned()
                .context("Missing `apiToken` in response")?,
        )
        .context("Failed to parse apiToken row")?;
        Ok((raw, row))
    }

    /// Call DELETE /auth/me/tokens/:id. Idempotent — already-revoked tokens return 200.
    pub fn revoke_token(&self, id: u32) -> Result<bool> {
        let auth = self
            .auth_header()
            .context("Not logged in. Run `xsil login` first.")?;

        let resp = self
            .client
            .delete(format!("{}/auth/me/tokens/{}", self.base_url, id))
            .header("Authorization", auth)
            .send()
            .context("Failed to reach the registry")?;

        let status = resp.status();
        let json: serde_json::Value = resp.json().unwrap_or(serde_json::Value::Null);

        if !status.is_success() {
            bail!(
                "{}",
                json.get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Failed to revoke token")
            );
        }

        Ok(json
            .get("alreadyRevoked")
            .and_then(|v| v.as_bool())
            .unwrap_or(false))
    }

    /// Call GET /auth/me and return the authenticated user's profile.
    pub fn whoami(&self) -> Result<UserProfile> {
        let auth = self
            .auth_header()
            .context("Not logged in. Run `xsil login` first.")?;

        let resp = self
            .client
            .get(format!("{}/auth/me", self.base_url))
            .header("Authorization", auth)
            .send()
            .context("Failed to reach the registry")?;

        let status = resp.status();
        let json: serde_json::Value = resp.json().context("Invalid response")?;

        if !status.is_success() {
            bail!(
                "{}",
                json.get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Not authenticated")
            );
        }

        let user: UserProfile = serde_json::from_value(json.get("user").cloned().unwrap_or(json))
            .context("Failed to parse user profile")?;

        Ok(user)
    }

    fn registry_error(json: &serde_json::Value, fallback: &str) -> String {
        json.get("error")
            .and_then(|v| v.as_str())
            .unwrap_or(fallback)
            .to_string()
    }

    fn registry_json(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&serde_json::Value>,
        require_auth: bool,
    ) -> Result<serde_json::Value> {
        let url = format!("{}{}", self.base_url, path);
        let mut req = self.client.request(method, url);
        if require_auth {
            let auth = self
                .auth_header()
                .context("Not logged in. Run `xsil login` first.")?;
            req = req.header("Authorization", auth);
        } else if let Some(auth) = self.auth_header() {
            req = req.header("Authorization", auth);
        }
        if let Some(b) = body {
            req = req.json(b);
        }

        let resp = req.send().context("Failed to reach the registry")?;
        let status = resp.status();
        let json: serde_json::Value = resp.json().context("Invalid response from registry")?;

        if !status.is_success() {
            bail!("{}", Self::registry_error(&json, "Registry request failed"));
        }
        Ok(json)
    }

    fn authed_json(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<serde_json::Value> {
        self.registry_json(method, path, body, true)
    }

    // ── Implementation coordination ───────────────────────────────────────────

    pub fn list_implementation_requests(
        &self,
        status: Option<&str>,
        capability: Option<&str>,
    ) -> Result<Vec<ImplementationRequest>> {
        let mut path = String::from("/implementation-requests");
        let mut qs = Vec::new();
        if let Some(s) = status.map(str::trim).filter(|s| !s.is_empty()) {
            qs.push(format!("status={}", urlencoding::encode(s)));
        }
        if let Some(c) = capability.map(str::trim).filter(|s| !s.is_empty()) {
            qs.push(format!("capability={}", urlencoding::encode(c)));
        }
        if !qs.is_empty() {
            path.push('?');
            path.push_str(&qs.join("&"));
        }

        let json = self.registry_json(reqwest::Method::GET, &path, None, false)?;
        let requests = json
            .get("requests")
            .cloned()
            .context("Missing `requests` in response")?;
        serde_json::from_value(requests).context("Failed to parse implementation requests")
    }

    pub fn list_package_implementation_requests(
        &self,
        slug: &str,
    ) -> Result<Vec<ImplementationRequest>> {
        let path = format!("/packages/{}/implementation-requests", slug);
        let json = self.registry_json(reqwest::Method::GET, &path, None, false)?;
        let requests = json
            .get("requests")
            .cloned()
            .context("Missing `requests` in response")?;
        serde_json::from_value(requests).context("Failed to parse implementation requests")
    }

    pub fn get_implementation_request(&self, id: u32) -> Result<ImplementationRequest> {
        let path = format!("/implementation-requests/{id}");
        let json = self.registry_json(reqwest::Method::GET, &path, None, false)?;
        let request = json
            .get("request")
            .cloned()
            .context("Missing `request` in response")?;
        serde_json::from_value(request).context("Failed to parse implementation request")
    }

    pub fn create_implementation_request(
        &self,
        slug: &str,
        body: &serde_json::Value,
    ) -> Result<ImplementationRequest> {
        let path = format!("/packages/{slug}/implementation-requests");
        let json = self.authed_json(reqwest::Method::POST, &path, Some(body))?;
        let request = json
            .get("request")
            .cloned()
            .context("Missing `request` in response")?;
        serde_json::from_value(request).context("Failed to parse implementation request")
    }

    pub fn patch_implementation_request(
        &self,
        id: u32,
        body: &serde_json::Value,
    ) -> Result<ImplementationRequest> {
        let path = format!("/implementation-requests/{id}");
        let json = self.authed_json(reqwest::Method::PATCH, &path, Some(body))?;
        let request = json
            .get("request")
            .cloned()
            .context("Missing `request` in response")?;
        serde_json::from_value(request).context("Failed to parse implementation request")
    }

    pub fn create_implementation_interest(&self, id: u32, body: &serde_json::Value) -> Result<()> {
        let path = format!("/implementation-requests/{id}/interests");
        self.authed_json(reqwest::Method::POST, &path, Some(body))?;
        Ok(())
    }

    pub fn list_my_implementation_requests(&self) -> Result<Vec<ImplementationRequest>> {
        let json = self.authed_json(reqwest::Method::GET, "/me/implementation-requests", None)?;
        let requests = json
            .get("requests")
            .cloned()
            .context("Missing `requests` in response")?;
        serde_json::from_value(requests).context("Failed to parse implementation requests")
    }

    /// Send the package through the server gate and wait until it is checked.
    pub fn check_on_server(&self, package: &[u8]) -> Result<serde_json::Value> {
        let auth = self
            .auth_header()
            .context("Not logged in. Run `xsil login` first.")?;
        let response = self
            .client
            .post(format!("{}/publications", self.base_url))
            .header("Authorization", &auth)
            .json(&serde_json::json!({ "package": b64(package) }))
            .send()
            .context("the server did not accept the publication")?;
        let status = response.status();
        let text = response.text().unwrap_or_default();
        if !status.is_success() {
            bail!("the server refused the package ({status}): {text}");
        }
        let started: serde_json::Value =
            serde_json::from_str(&text).context("the server reply was not JSON")?;
        let id = started
            .get("id")
            .and_then(|v| v.as_str())
            .context("the server reply has no job id")?
            .to_string();
        println!("{} Server check {id} queued.", "➤".blue());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(25 * 60);
        loop {
            if std::time::Instant::now() > deadline {
                bail!("the server check {id} did not finish within 25 minutes");
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
            let response = self
                .client
                .get(format!("{}/experiments/{id}", self.base_url))
                .header("Authorization", &auth)
                .send()
                .context("could not read the server check")?;
            let view: serde_json::Value = response
                .json()
                .context("the server check reply was not JSON")?;
            let state = view.get("status").and_then(|v| v.as_str()).unwrap_or("");
            match state {
                "done" => {
                    println!("{} Server check {id} passed.", "✔".green());
                    return Ok(view);
                }
                "error" => {
                    let reason = view
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or("the server check failed");
                    bail!("{reason}");
                }
                "queued" | "running" => {
                    println!("{} Server check {id} is {state}.", "➤".blue());
                }
                _ => {}
            }
        }
    }

    /// True when the registry already has this slug.
    pub fn package_exists(&self, slug: &str) -> Result<bool> {
        let resp = self
            .client
            .get(format!("{}/packages/{}", self.base_url, slug))
            .send()
            .context("Failed to connect to registry")?;
        if resp.status().is_success() {
            return Ok(true);
        }
        if resp.status().as_u16() == 404 {
            return Ok(false);
        }
        bail!("Registry error: {}", resp.status());
    }

    /// Create the catalog row for a package that passed the server check.
    pub fn create_package(&self, manifest: &Manifest) -> Result<()> {
        let auth = self
            .auth_header()
            .context("Not logged in. Run `xsil login` first.")?;
        let keywords = manifest
            .keywords
            .as_ref()
            .map(|words| words.join(","))
            .unwrap_or_default();
        let mut body = serde_json::json!({
            "name": manifest.name,
            "description": manifest.description,
            "keywords": keywords,
        });
        let closed = manifest.rtl.as_deref() == Some("closed");
        let optional = [
            ("license", manifest.license.as_deref()),
            ("rtl", manifest.rtl.as_deref()),
            ("licensingContact", manifest.contact.as_deref()),
            (
                "repositoryUrl",
                manifest.repository.as_deref().filter(|_| !closed),
            ),
            ("homepageUrl", manifest.homepage.as_deref()),
            ("standardStatus", manifest.standard_status.as_deref()),
            ("authority", manifest.authority.as_deref()),
        ];
        for (key, value) in optional {
            if let Some(value) = value {
                body[key] = serde_json::Value::String(value.to_string());
            }
        }
        let resp = self
            .client
            .post(format!("{}/packages", self.base_url))
            .header("Authorization", auth)
            .json(&body)
            .send()
            .context("Failed to reach the registry")?;
        let status = resp.status();
        if status.as_u16() == 409 {
            return Ok(());
        }
        if !status.is_success() {
            let json: serde_json::Value = resp.json().unwrap_or_default();
            bail!(
                "Could not register the package ({}): {}",
                status,
                json.get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown error")
            );
        }
        Ok(())
    }

    // ── Package publish ───────────────────────────────────────────────────────

    /// Upload a `.xsil` archive to the registry as a new package version.
    #[allow(clippy::too_many_arguments)]
    pub fn publish(
        &self,
        slug: &str,
        version: &str,
        changelog: &str,
        isa: &str,
        targets_json: &str,
        toolchain: &str,
        keywords_csv: &str,
        checksum_payload: &str,
        checksum_archive: &str,
        size: u64,
        xsil_bytes: Vec<u8>,
    ) -> Result<serde_json::Value> {
        let auth = self
            .auth_header()
            .context("Not logged in. Run `xsil login` first.")?;

        let file_part = reqwest::blocking::multipart::Part::bytes(xsil_bytes)
            .file_name(format!("{}-{}.xsil", slug, version))
            .mime_str("application/octet-stream")?;

        let form = reqwest::blocking::multipart::Form::new()
            .part("file", file_part)
            .text("version", version.to_string())
            .text("changelog", changelog.to_string())
            .text("isa", isa.to_string())
            .text("targets", targets_json.to_string())
            .text("toolchain", toolchain.to_string())
            .text("keywords", keywords_csv.to_string())
            .text("checksumPayload", checksum_payload.to_string())
            .text("checksumArchive", checksum_archive.to_string())
            .text("size", size.to_string());

        let resp = self
            .client
            .post(format!("{}/packages/{}/versions", self.base_url, slug))
            .header("Authorization", auth)
            .multipart(form)
            .send()
            .context("Failed to reach the registry")?;

        let status = resp.status();
        let json: serde_json::Value = resp.json().context("Invalid response from registry")?;

        if !status.is_success() {
            bail!(
                "Publish failed ({}): {}",
                status,
                json.get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown error")
            );
        }

        Ok(json)
    }

    // ── Package search / fetch ────────────────────────────────────────────────

    /// Search the registry. Empty query returns all packages.
    pub fn search_packages(&self, query: &str) -> Result<Vec<RegistryPackage>> {
        let url = if query.trim().is_empty() {
            format!("{}/packages", self.base_url)
        } else {
            format!(
                "{}/packages?q={}",
                self.base_url,
                urlencoding::encode(query)
            )
        };
        let resp = self
            .client
            .get(&url)
            .send()
            .context("Failed to connect to registry")?;
        if !resp.status().is_success() {
            bail!("Search failed: {}", resp.status());
        }
        let list: Vec<RegistryPackage> = resp.json().context("Failed to parse search results")?;
        Ok(list)
    }

    /// Fetch metadata for a single package by slug.
    pub fn get_package(&self, slug: &str) -> Result<RegistryPackage> {
        let url = format!("{}/packages/{}", self.base_url, slug);
        // The owner of a closed package is the only account that gets its link.
        let mut req = self.client.get(&url);
        if let Some(auth) = self.auth_header() {
            req = req.header("Authorization", auth);
        }
        let resp = req.send().context("Failed to connect to registry")?;
        if resp.status().as_u16() == 404 {
            bail!("Package '{}' not found in the registry.", slug);
        }
        if !resp.status().is_success() {
            bail!("Registry error: {}", resp.status());
        }
        let pkg: RegistryPackage = resp.json().context("Failed to parse package metadata")?;
        Ok(pkg)
    }

    /// Fetch backend-evaluated encoding conflicts for one extension id.
    pub fn get_package_conflicts(&self, extension_id: u32) -> Result<PackageConflictsResponse> {
        let url = format!("{}/api/package/{}/conflicts", self.base_url, extension_id);
        let resp = self
            .client
            .get(&url)
            .send()
            .context("Failed to connect to registry conflict endpoint")?;
        if !resp.status().is_success() {
            bail!("Conflict endpoint error: {}", resp.status());
        }
        resp.json()
            .context("Failed to parse conflict response from registry")
    }

    /// Check one candidate opcode tuple against current registry state.
    pub fn check_opcode_collision(
        &self,
        request: &OpcodeCheckRequest,
    ) -> Result<OpcodeCheckResponse> {
        let url = format!("{}/api/opcodes/check", self.base_url);
        let resp = self
            .client
            .post(&url)
            .json(request)
            .send()
            .context("Failed to connect to registry opcode-check endpoint")?;
        if !resp.status().is_success() {
            bail!("Opcode-check endpoint error: {}", resp.status());
        }
        resp.json()
            .context("Failed to parse opcode-check response from registry")
    }

    /// Call `PATCH /packages/:slug/versions/:version` to yank or restore a version.
    ///
    /// Scoped slugs (`@scope/pkg`) are passed verbatim; the backend route
    /// handles `/@:scope/:name/versions/:version` transparently.
    pub fn yank_version(
        &self,
        slug: &str,
        version: &str,
        yanked: bool,
        reason: Option<&str>,
    ) -> Result<serde_json::Value> {
        let token = self
            .load_token()
            .context("Not logged in. Run `xsil login` first.")?;

        let url = format!("{}/packages/{}/versions/{}", self.base_url, slug, version);

        let mut body = serde_json::json!({ "yanked": yanked });
        if let Some(r) = reason {
            body["reason"] = serde_json::Value::String(r.to_string());
        }

        let resp = self
            .client
            .patch(&url)
            .header("Authorization", format!("Bearer {}", token))
            .json(&body)
            .send()
            .context("Failed to reach the registry")?;

        let status = resp.status();
        let json: serde_json::Value = resp.json().context("Invalid response from registry")?;

        if !status.is_success() {
            bail!(
                "{}",
                json.get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown registry error")
            );
        }

        Ok(json)
    }

    /// Download a file from an arbitrary URL, attaching the Bearer token if available.
    pub fn download_from_url(&self, url: &str) -> Result<Vec<u8>> {
        let mut req = self.client.get(url);
        if let Some(auth) = self.auth_header() {
            req = req.header("Authorization", auth);
        }
        let mut resp = req.send().context("Failed to download file")?;
        if !resp.status().is_success() {
            bail!("Download failed: {}", resp.status());
        }
        let mut buffer = Vec::new();
        resp.read_to_end(&mut buffer)?;
        Ok(buffer)
    }

    /// Resolve resolved-mode dependency URLs through the backend so auth/policy is enforced.
    /// Returns a map keyed by "<name>::<version>::<platform>::<sha256>".
    pub fn resolve_artifacts(
        &self,
        dependencies: &serde_json::Value,
    ) -> Result<HashMap<String, String>> {
        let auth = self
            .auth_header()
            .context("Not logged in. Run `xsil login` first to resolve dependency artifacts.")?;

        let body = serde_json::json!({ "dependencies": dependencies });
        let resp = self
            .client
            .post(format!("{}/api/artifacts/resolve", self.base_url))
            .header("Authorization", auth)
            .json(&body)
            .send()
            .context("Failed to reach artifact resolver endpoint")?;

        let status = resp.status();
        let json: serde_json::Value = resp
            .json()
            .context("Invalid response from artifact resolver")?;
        if !status.is_success() {
            bail!(
                "Artifact resolve failed ({}): {}",
                status,
                json.get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown error")
            );
        }

        let parsed: ResolveArtifactsResponse =
            serde_json::from_value(json).context("Failed to parse resolved artifacts response")?;
        if !parsed.missing.is_empty() {
            let sample = parsed
                .missing
                .iter()
                .take(3)
                .map(|m| format!("{}@{} [{}]", m.name, m.version, m.platform))
                .collect::<Vec<_>>()
                .join(", ");
            bail!(
                "Missing dependency artifacts in ExtenSilica registry: {}{}",
                sample,
                if parsed.missing.len() > 3 { "..." } else { "" }
            );
        }

        let mut out = HashMap::new();
        for r in parsed.resolved {
            let key = Self::dependency_key(&r.name, &r.version, &r.platform, &r.sha256);
            out.insert(key, r.url);
        }
        Ok(out)
    }
}
