//! Confinement des chemins au dossier du projet.

use std::path::{Component, Path, PathBuf};

use crate::{Error, Result};

/// Chemin relatif sans `..`, racine ni préfixe de lecteur.
pub fn is_safe_relative(path: &Path) -> bool {
    let mut components = path.components().peekable();
    components.peek().is_some() && components.all(|c| matches!(c, Component::Normal(_)))
}

/// Résout un chemin existant fourni par un tiers (MCP) et refuse tout ce qui sort
/// de `root`, y compris à travers un lien symbolique.
pub fn resolve_inside(root: &Path, path: &Path) -> Result<PathBuf> {
    let forbidden = || Error::PathForbidden(path.display().to_string());
    if path.components().any(|c| c == Component::ParentDir) {
        return Err(forbidden());
    }

    let root = dunce::canonicalize(root)?;
    // Ne pas distinguer « absent » de « interdit » hors du projet.
    let full = dunce::canonicalize(root.join(path)).map_err(|_| forbidden())?;
    if full.starts_with(&root) {
        Ok(full)
    } else {
        Err(forbidden())
    }
}

/// Garde les caractères sûrs d'un nom de fichier.
pub fn sanitize_file_stem(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') {
                c
            } else {
                '-'
            }
        })
        .take(80)
        .collect();

    let clean = clean.trim_matches([' ', '-']);
    if clean.is_empty() {
        "kadra".into()
    } else {
        clean.into()
    }
}

/// Premier chemin libre parmi `stem.ext`, `stem-2.ext`, …
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let mut candidate = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;

    while candidate.exists() {
        candidate = dir.join(format!("{stem}-{n}.{ext}"));
        n += 1;
    }

    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_relative() {
        assert!(is_safe_relative(Path::new("media/a.mp4")));
        for bad in ["", "../a", "media/../../a", "/etc/passwd"] {
            assert!(!is_safe_relative(Path::new(bad)), "{bad}");
        }

        #[cfg(windows)]
        assert!(!is_safe_relative(Path::new(r"C:\a.mp4")));
    }

    #[test]
    fn resolve_stays_inside() {
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("projet");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("a.mp4"), "x").unwrap();
        std::fs::write(outer.path().join("b.mp4"), "x").unwrap();
        std::fs::create_dir(outer.path().join("projet-bis")).unwrap();
        std::fs::write(outer.path().join("projet-bis/c.mp4"), "x").unwrap();

        assert!(resolve_inside(&root, Path::new("a.mp4")).is_ok());
        assert!(resolve_inside(&root, &root.join("a.mp4")).is_ok());
        assert!(resolve_inside(&root, Path::new("../b.mp4")).is_err());
        assert!(resolve_inside(&root, &outer.path().join("b.mp4")).is_err());
        assert!(resolve_inside(&root, &outer.path().join("projet-bis/c.mp4")).is_err());
        assert!(resolve_inside(&root, Path::new("absent.mp4")).is_err());
    }

    #[test]
    fn sanitizes_names() {
        assert_eq!(sanitize_file_stem("../../évil:name"), "évil-name");
        assert_eq!(sanitize_file_stem("///"), "kadra");
    }
}
