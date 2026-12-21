# Changelog

All notable changes to the `xsil` CLI. Format loosely follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **Closed RTL.** The manifest has `rtl` (`open` or `closed`) and `contact`,
  and `xsil new` has `--rtl` and `--contact`. A license off the open list
  requires `closed`. The server measures and runs a closed package, and no
  other account can download it. The open list now has CERN-OHL-P/W/S-2.0,
  SHL-0.51 and `Apache-2.0 WITH SHL-2.0`.

### Changed

- **`xsil install`** of an extension with closed RTL says that it runs only on
  the server and shows the licensing contact.

### Fixed

- The `LICENSE` that `xsil new` writes for a proprietary license no longer
  points to a page of SPDX that does not exist.

## [0.3.2] — 2026-12-20

### Added

- **`xsil try` prints the measurement**: the core, the cycles and the time of
  `xs_ref` and `xs_acc`, and the gain in time. The time uses the median clock
  in the published record of the extension.
- **Optional `authors` in the manifest**, each with an optional `country` of
  affiliation. `xsil new` writes the field as a `//` comment, and the CLI
  accepts full-line `//` comments in `manifest.json`. The packed archive
  carries plain JSON.

## [0.2.16] — 2026-12-12

### Added

- **`xsil try`** sends a C file to the experiment service and prints the
  result. The default API is production (`https://api.extensilica.com`).
  `--api` or `XSIL_EXPERIMENT_API` points at another one, including a local
  service. `--private` deletes the source after the run. The owner is the
  account of the token stored by `xsil login`.

### Changed

- **`xsil run` and `xsil test` are obsolete.** They still run, so existing
  packages keep working, and the help and the execution document say so.
  A measurement is `xsil try`.

## [0.2.8] — 2026-05-21

### Fixed

- **Default registry URL points at production** (`https://api.extensilica.com`)
  instead of `http://localhost:3001`. Previous 0.2.x releases shipped the
  development default in the published binary, so a fresh `cargo install xsil`
  on any machine without a pre-existing `~/.extensilica/config.json` would
  immediately fail with "Connection refused" trying to talk to a local
  backend that wasn't running.

### Added

- **`XSIL_REGISTRY` environment variable** override. Resolution order is now:
  `~/.extensilica/config.json` → `$XSIL_REGISTRY` → baked-in default. Useful
  for running the CLI against a local dev backend without touching the
  config file:

  ```bash
  XSIL_REGISTRY=http://localhost:3001 xsil search foo
  ```

## [0.2.7] — 2026-05-14

### Changed

- **Switch `reqwest` from `native-tls` to `rustls-tls`.** TLS now lives
  entirely in Rust (rustls + ring + webpki-roots). The binary no longer
  links against the system OpenSSL, and `cargo install xsil` no longer
  needs `pkg-config` or `libssl-dev` on the host — a stock Ubuntu /
  Debian / Alpine / Docker scratch with just a Rust toolchain is enough.
- Description tightened: emphasizes that the CLI is the **reference
  implementation** for the `.xsil` package format — used to **create,
  validate, package, test, run, and publish** RISC-V instruction
  extensions.

### Removed

- Dropped the `openssl = "=0.10.78"`, `openssl-sys = "=0.9.114"`, and
  `native-tls = "=0.2.11"` pins added in 0.2.5/0.2.6. The chain that
  motivated them is gone with the rustls switch.

### Notes

- This closes the "transitive MSRV / system-library" series of patches
  (0.2.4 clap, 0.2.5 rpassword, 0.2.6 openssl). All three were symptoms
  of relying on the system OpenSSL stack — rustls removes the root cause.

## [0.2.6] — 2026-05-14

### Fixed

- Pin `openssl = "=0.10.78"`. `openssl 0.10.79+` raises MSRV to **1.80**,
  which Ubuntu 22.04 / Debian 12 don't ship. With this pin, an unlocked
  `cargo install xsil` still resolves an openssl that compiles on Rust 1.74+.
- README now recommends `cargo install --locked xsil` as the canonical
  install. The bundled `Cargo.lock` already pins everything to a known-good
  set; `--locked` makes Cargo honor it instead of re-resolving the dep graph.

### Notes

- This is the third "transitive dep MSRV creep" patch in the 0.2.x line.
  Going forward, expect `--locked` to be the recommended install path so
  we don't need to chase every dependency MSRV bump.

## [0.2.5] — 2026-05-14

### Fixed

- Pin `rpassword` to `~7.4` so `cargo install xsil` keeps building on
  Cargo 1.75 (Ubuntu 22.04 / Debian 12 default). `rpassword 7.5.x`
  bumped its edition to `2024`, which requires Cargo ≥ 1.85 and broke
  the install on stable distros.

### Compatibility

- No behavior change. The 7.4 line is API-compatible with 7.3 — affected
  only the lockfile selection.

## [0.2.4] — 2026-05-13

### Fixed

- Pin `clap = "=4.5.53"` and `clap_lex = "=0.7.6"`. Newer clap minor
  releases require `edition2024`, which is unavailable on Cargo 1.75
  (Ubuntu 22.04 stock).

## [0.2.3] — 2026-05-17

### Added

- New `xsil request` subcommand for **implementation coordination** (Phase C):
  - `xsil request create <package>` — file a draft request (`--title`,
    `--description` or `--description-file`, optional funding contact fields).
  - `xsil request list` — browse open requests (`--status`, `--capability`).
  - `xsil request list <package>` — requests on one package.
  - `xsil request show <id>` — full request detail.
  - `xsil request mine` — your created, assigned, or interested requests.
  - `xsil request open <id>` — publish a draft as open.
  - `xsil request cancel <id>` — cancel when permitted.
  - `xsil request interest <id>` — express implementer interest (`--message`).
- Client-side guard rejects structured payment fields (`amount`, `wallet`,
  `escrow`, etc.) before any API call — mirrors the registry policy.

### Compatibility

- Requires a registry with implementation coordination endpoints (ExtenSilica
  Phase C, deployed on `api.extensilica.com`). Older registries return `404`.

## [0.2.2] — 2026-05-11

### Added

- `xsil login` now mints a **named** API token on the registry (default
  `xsil-cli @ <hostname>`, overridable with `--name <label>`). Each
  device / CLI install / CI bot can therefore hold its own credential
  without invalidating other sessions, mirroring how `npm`, `cargo` and
  `gh` handle authentication. Hostname is detected without new
  dependencies (`$HOSTNAME` → `/etc/hostname` → `hostname` command).
- New `xsil token` subcommand for managing tokens directly from the
  shell:
  - `xsil token list`   — print every token on the current account
    (live and revoked), with `id`, name, created and last-used columns.
  - `xsil token create <name>` — mint a fresh token; the raw value is
    printed **once**, with a copy-this-now banner.
  - `xsil token revoke <id>` — revoke a single token (idempotent; tells
    you when the token was already revoked).

### Compatibility

- These features require a registry running the `ApiToken` schema (commits
  `ff0fbe4` + `8611652` in the ExtenSilica registry repo, deployed to
  `api.extensilica.com`). Running `xsil token *` against an older
  registry will return `404 /auth/me/tokens`. `xsil login` itself remains
  backwards compatible: older registries simply ignore the new `name`
  field in the request body.

## [0.2.1] — 2026-05-09

### Documentation

- Document the `standardStatus` / `authority` prompts in `xsil new` and the
  matching `--standard-status` / `--authority` flags. These were already
  required by the CLI as of v0.2.0; the crates.io front-page README simply
  didn't describe them.
- Document that **provenance** (`portStatus`: `seeded` / `community_port` /
  `claimed` / `official` / `archived`) is a registry-side field. The CLI
  does not read or write it, and the registry will ignore any `portStatus`
  value you place in `manifest.json`. Tracks xsil spec v2.2 (§4.8).

### No behavioural changes

The CLI binary is identical to v0.2.0 in semantics and on-disk output. This
release is a documentation refresh published so the crates.io page matches
what the tool actually does.

## [0.2.0] — 2026-05-08

### Added

- `xsil new` now prompts (and accepts `--standard-status` / `--authority`
  flags) for an honest classification of the extension's relationship to the
  RISC-V standard. Both fields are mandatory and propagate into
  `manifest.json` at the top level. Unknown `standardStatus` values are
  rejected.
- Default `xsil init` scaffold now populates `standardStatus = "custom"`
  and `authority = "TODO: who defines this extension?"` so the resulting
  package validates out of the box.

## [0.1.0] — 2026-04

Initial public release on crates.io.
