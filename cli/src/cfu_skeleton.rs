//! Files `xsil new` adds so an unedited package can be checked on the NEORV32 CFU.

use anyhow::{Context, Result};
use std::fs;
use std::path::Path;

fn write(root: &Path, rel: &str, contents: &str) -> Result<()> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    fs::write(&path, contents).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

pub fn write_neorv32_cfu(root: &Path) -> Result<()> {
    write(
        root,
        "rtl/neorv32/neorv32_cpu_alu_cfu.vhd",
        include_str!("../templates/neorv32_cpu_alu_cfu.vhd"),
    )?;
    write(
        root,
        "rtl/neorv32/neorv32_cpu_alu_cfu.v",
        include_str!("../templates/neorv32_cpu_alu_cfu.v"),
    )?;
    write(root, "include/cfu.h", include_str!("../templates/cfu.h"))?;
    write(
        root,
        "examples/neorv32/cfu.h",
        include_str!("../templates/cfu.h"),
    )?;
    write(
        root,
        "examples/neorv32/xs_user.c",
        include_str!("../templates/xs_user.c"),
    )?;
    write(
        root,
        "examples/neorv32/gen_input.py",
        include_str!("../templates/gen_input.py"),
    )?;
    write(
        root,
        "examples/neorv32/manifest",
        include_str!("../templates/case_manifest"),
    )?;
    let inputs = root.join("tests/inputs.bin");
    if let Some(parent) = inputs.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(inputs, [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88])?;
    Ok(())
}
