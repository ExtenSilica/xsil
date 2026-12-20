# xsil

Reference CLI for the **`.xsil`** RISC-V ISA extension package format.

`xsil` lets you describe a custom RISC-V instruction set extension, scaffold a
runnable package (with Spike extension skeleton, opcodes, tests and examples),
run it locally, and publish it to a registry — without waiting for silicon.

## TL;DR

```bash
cargo install xsil
xsil new my-ext     # NEORV32 CFU skeleton
xsil try prog.c     # send C to the experiment service
xsil publish .      # server check, then the catalog
```

## Install

**Recommended** — prebuilt binary (no Rust toolchain required):

```bash
curl -fsSL https://extensilica.com/install.sh | sh
```

Or from [GitHub Releases](https://github.com/ExtenSilica/xsil/releases).

**From source** — needs a recent Rust toolchain (`rustup` stable; Ubuntu `apt install cargo` is often too old for unpinned builds):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup update stable
cargo install xsil --locked
```

Use `--locked` so dependency versions match the crate’s `Cargo.lock`.

## `xsil new` — NEORV32 CFU skeleton

The wizard writes a package the server can check without further edits.
The default ISA is `RV32IMC_ZICSR_ZIFENCEI`. It asks for the package
name, version, license, repository URL, and the honest classification
(`standardStatus` and `authority`). Both classification fields are
mandatory. Label a package `ratified` only when RISC-V International
has frozen the spec.

The generated tree includes:

- `manifest.json` and `opcodes.json` — metadata and the `cfu.inc` encoding
- `rtl/neorv32/neorv32_cpu_alu_cfu.vhd` and the Verilog model of the same CFU
- `include/cfu.h` and `examples/neorv32/` — header, `xs_ref`/`xs_acc`, inputs
- `LICENSE`, `CHANGELOG.md`, and `README.md`

`xsil publish .` sends that directory to the server. The server checks
the format, the RTL, the model, the synthesis, and the test. When the
check passes, the package is registered and its page shows the checked
section.

Prefer non-interactive? Use `xsil init <name>` for a minimal scaffold,
or pass `xsil new` the same fields as flags:

```bash
xsil new my-ext \
  --description "What it does, in one line." \
  --isa     "RV64G_Zbkb" \
  --license "Apache-2.0" \
  --repository      "https://github.com/you/my-ext" \
  --standard-status "vendor" \
  --authority       "ACME Corp."
```

## What `xsil` does **not** touch

A package's **provenance** on a registry — whether it was auto-seeded
from upstream, ported by the community, claimed by the maintainer, or
admin-verified as official — is tracked server-side in a separate
`portStatus` field. The CLI does not read or write it; the registry
sets it for you (see spec §4.8). This is intentional: it prevents
publishers from misrepresenting themselves as the official upstream
maintainer.

## What is `.xsil`?

A `.xsil` is a reproducible, gzipped tarball with SHA-256 payload checksums
that bundles everything needed to describe and exercise a custom RISC-V
extension. The format spec lives at
<https://github.com/ExtenSilica/xsil/blob/main/spec/xsil.md>.

## Common commands

| Command | What it does |
| --- | --- |
| `xsil new` | NEORV32 CFU skeleton |
| `xsil init <name>` | Non-interactive minimal scaffold |
| `xsil try <file.c>` | Send C to the experiment service and print cycles, time and gain |
| `xsil publish <path>` | Server check, then register the package |
| `xsil install <pkg>` | Install a published package from the registry |
| `xsil login` | Authenticate against the registry |
| `xsil search <query>` | Search the registry |
| `xsil request …` | File and browse implementation requests (coordination, no payments) |

The hosted registry, web UI, and an equivalent web wizard are at
<https://extensilica.com>.

## License

ISC — see `LICENSE`.
