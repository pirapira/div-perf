//! Loading the curated benchmark input vectors from `vectors/vectors.toml`.

use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
struct VectorsFile {
    vector: Vec<Vector>,
}

/// One (dividend, divisor) benchmark case. `a` and `b` are decimal or `0x`-hex
/// strings (see `encode::parse_uint`).
#[derive(Deserialize, Clone)]
pub struct Vector {
    pub name: String,
    pub a: String,
    pub b: String,
    #[serde(default)]
    pub note: String,
}

pub fn load(path: &Path) -> Result<Vec<Vector>> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading vectors file {}", path.display()))?;
    let parsed: VectorsFile =
        toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    Ok(parsed.vector)
}
