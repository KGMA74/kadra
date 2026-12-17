//! Skills : règles de goût lues par Claude, servies comme ressources MCP.
//!
//! Chaque skill est embarqué dans le binaire. Un fichier `skills/<nom>/SKILL.md` dans le
//! dossier de données de Kadra le remplace, relu à chaque lecture : on affine les règles
//! sans republier l'application.

use std::path::Path;

/// Préfixe des adresses des skills.
pub const SCHEME: &str = "skill://kadra/";

/// Nom, texte embarqué.
pub const SKILLS: [(&str, &str); 6] = [
    ("direction", include_str!("../skills/direction/SKILL.md")),
    ("motion", include_str!("../skills/motion/SKILL.md")),
    ("typo-color", include_str!("../skills/typo-color/SKILL.md")),
    ("captions", include_str!("../skills/captions/SKILL.md")),
    ("audio", include_str!("../skills/audio/SKILL.md")),
    ("review", include_str!("../skills/review/SKILL.md")),
];

pub const SOURCES: &str = include_str!("../skills/SOURCES.md");

pub mod proposals;

/// Une ressource servie : adresse, nom et description.
pub struct Entry {
    pub uri: String,
    pub name: String,
    pub description: String,
}

/// Toutes les ressources des skills, sources comprises.
pub fn entries() -> Vec<Entry> {
    let skills = SKILLS.iter().map(|(name, text)| Entry {
        uri: format!("{SCHEME}{name}/SKILL.md"),
        name: format!("kadra-{name}"),
        description: field(text, "description").unwrap_or_default().into(),
    });

    let sources = Entry {
        uri: format!("{SCHEME}SOURCES.md"),
        name: "kadra-skill-sources".into(),
        description: "Sources and confidence levels cited by the Kadra skills".into(),
    };

    skills.chain(std::iter::once(sources)).collect()
}

/// Texte d'une ressource, la surcharge locale d'abord. `None` : adresse inconnue.
pub fn read(uri: &str, data_dir: Option<&Path>) -> Option<String> {
    let path = uri.strip_prefix(SCHEME)?;
    if path == "SOURCES.md" {
        return Some(SOURCES.into());
    }

    let name = path.strip_suffix("/SKILL.md")?;
    let embedded = SKILLS.iter().find(|(n, _)| *n == name)?.1;

    Some(local(name, data_dir).unwrap_or_else(|| embedded.into()))
}

/// Skills remplacés par un fichier du dossier de données.
pub fn overridden(data_dir: Option<&Path>) -> Vec<&'static str> {
    SKILLS
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| local(name, data_dir).is_some())
        .collect()
}

/// Fichier qui remplace la version embarquée d'un skill.
pub fn local_path(data_dir: &Path, name: &str) -> std::path::PathBuf {
    data_dir.join("skills").join(name).join("SKILL.md")
}

fn local(name: &str, data_dir: Option<&Path>) -> Option<String> {
    let text = std::fs::read_to_string(local_path(data_dir?, name)).ok()?;

    // Un fichier vide ou sans en-tête ne remplace rien : mieux vaut la règle embarquée.
    text.starts_with("---").then_some(text)
}

/// Texte livré d'un skill.
pub fn embedded(name: &str) -> Option<&'static str> {
    SKILLS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, text)| *text)
}

/// Lignes de règle de la section « Rules » : puces ou étapes numérotées.
pub fn rules_of(text: &str) -> Vec<&str> {
    let section = text.split("## Rules").nth(1).unwrap_or_default();
    let section = section.split("\n## ").next().unwrap_or_default();

    section
        .lines()
        .map(str::trim)
        .filter(|line| {
            line.starts_with("- ")
                || line
                    .split_once(". ")
                    .is_some_and(|(n, _)| n.parse::<u32>().is_ok())
        })
        .collect()
}

/// Identifiants du tableau de SOURCES.md, avec leur niveau maximal.
pub fn sources_table() -> Vec<(String, String)> {
    const LEVELS: [&str; 3] = ["standard", "reference", "heuristic"];

    SOURCES
        .lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let id = cells.get(1)?.strip_prefix('`')?.strip_suffix('`')?;
            let level = cells.get(cells.len().checked_sub(2)?)?;
            Some((id.to_string(), level.to_string()))
        })
        .filter(|(_, level)| LEVELS.contains(&level.as_str()))
        .collect()
}

/// Valeur d'un champ de l'en-tête YAML (une ligne `clé: valeur`).
pub fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let header = text.strip_prefix("---")?.split("\n---").next()?;

    header.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        (k.trim() == key).then(|| v.trim())
    })
}

#[cfg(test)]
mod tests;
