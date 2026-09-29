//! Minimal folder browser for picking the download destination. The server
//! only listens on localhost by default, so this exposes the local disk to
//! the local user only.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Serialize;

#[derive(Serialize)]
pub struct Listing {
    pub path: String,
    pub parent: Option<String>,
    pub dirs: Vec<String>,
    pub shortcuts: Vec<Shortcut>,
}

#[derive(Serialize)]
pub struct Shortcut {
    pub label: String,
    pub path: String,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

fn shortcuts() -> Vec<Shortcut> {
    let Some(home) = home() else { return vec![] };
    let mut out = vec![Shortcut { label: "Inicio".into(), path: home.display().to_string() }];
    for (label, names) in [("Música", ["Música", "Music"]), ("Descargas", ["Descargas", "Downloads"])] {
        if let Some(p) = names.iter().map(|n| home.join(n)).find(|p| p.is_dir()) {
            out.push(Shortcut { label: label.into(), path: p.display().to_string() });
        }
    }
    out
}

/// Subfolders of `path` (hidden ones skipped), sorted case-insensitively.
pub fn list(path: &Path) -> Result<Listing> {
    if !path.is_absolute() {
        bail!("la ruta debe ser absoluta");
    }
    let path = path.canonicalize().with_context(|| format!("no existe {}", path.display()))?;
    let mut dirs: Vec<String> = std::fs::read_dir(&path)
        .with_context(|| format!("no se puede leer {}", path.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    dirs.sort_by_key(|d| d.to_lowercase());
    Ok(Listing {
        parent: path.parent().map(|p| p.display().to_string()),
        path: path.display().to_string(),
        dirs,
        shortcuts: shortcuts(),
    })
}

/// Creates `name` inside `parent` and returns its path.
pub fn mkdir(parent: &Path, name: &str) -> Result<PathBuf> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
        bail!("nombre de carpeta no válido");
    }
    let path = parent.join(name);
    std::fs::create_dir_all(&path).with_context(|| format!("no se pudo crear {}", path.display()))?;
    Ok(path.canonicalize()?)
}
