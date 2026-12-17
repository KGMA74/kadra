use super::*;

const LEVELS: [&str; 3] = ["standard", "reference", "heuristic"];

/// Identifiants du tableau de SOURCES.md, avec leur niveau maximal.
fn sources() -> Vec<(String, String)> {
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

fn rank(level: &str) -> usize {
    LEVELS
        .iter()
        .position(|l| *l == level)
        .unwrap_or(usize::MAX)
}

/// Lignes de règle de la section « Rules » : puces ou étapes numérotées.
fn rules(text: &str) -> Vec<&str> {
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

#[test]
fn every_skill_has_a_header() {
    for (name, text) in SKILLS {
        assert!(text.starts_with("---"), "{name}");
        assert_eq!(field(text, "name"), Some(format!("kadra-{name}").as_str()));
        assert_eq!(field(text, "version"), Some("1.0.0"), "{name}");
        assert!(
            field(text, "description").is_some_and(|d| d.len() > 20),
            "{name}"
        );
    }
}

#[test]
fn every_cited_source_exists() {
    let known = sources();
    assert!(known.len() >= 14, "{known:?}");

    for (name, text) in SKILLS {
        let listed = field(text, "sources").unwrap_or_default();
        let listed: Vec<&str> = listed
            .trim_matches(|c| c == '[' || c == ']')
            .split(',')
            .map(str::trim)
            .collect();

        for id in &listed {
            assert!(known.iter().any(|(k, _)| k == id), "{name} : {id}");
        }

        for rule in rules(text) {
            let tag = rule
                .rsplit_once('[')
                .and_then(|(_, tag)| tag.strip_suffix(']'))
                .unwrap_or_else(|| panic!("{name} : règle sans source : {rule}"));
            let (id, level) = tag
                .split_once(" · ")
                .unwrap_or_else(|| panic!("{name} : {tag}"));

            assert!(listed.contains(&id), "{name} : {id} absent de sources");
            let (_, max) = known.iter().find(|(k, _)| k == id).unwrap();
            assert!(rank(level) >= rank(max), "{name} : {id} au-delà de {max}");
        }
    }
}

#[test]
fn every_skill_has_rules() {
    for (name, text) in SKILLS {
        assert!(rules(text).len() >= 5, "{name}");
    }
}

#[test]
fn resources_are_listed_and_read() {
    let entries = entries();
    assert_eq!(entries.len(), 7);

    for entry in &entries {
        let text = read(&entry.uri, None).unwrap();
        assert!(text.starts_with("---") || entry.uri.ends_with("SOURCES.md"));
    }

    assert!(read("skill://kadra/nothing/SKILL.md", None).is_none());
    assert!(read("kadra://project", None).is_none());
}

#[test]
fn a_local_file_replaces_the_embedded_skill() {
    let dir = tempfile::tempdir().unwrap();
    let uri = "skill://kadra/motion/SKILL.md";
    assert!(overridden(Some(dir.path())).is_empty());

    let file = local_path(dir.path(), "motion");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "---\nname: kadra-motion\nversion: 1.0.1\n---\nlocal").unwrap();

    assert!(read(uri, Some(dir.path())).unwrap().ends_with("local"));
    assert_eq!(overridden(Some(dir.path())), ["motion"]);

    // Un fichier sans en-tête est ignoré.
    std::fs::write(&file, "oops").unwrap();
    assert!(read(uri, Some(dir.path())).unwrap().contains("# Motion"));
}
