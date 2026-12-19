use super::*;

fn draft(rule: &str, change: &str) -> Draft {
    Draft {
        skill: "typo-color".into(),
        rule: rule.into(),
        change: change.into(),
        reason: "The user found the labels too small on a phone".into(),
        evidence: "Video of 12/17, labels at 42 px".into(),
        limit: None,
    }
}

/// Fichiers écrits dans le dossier de données, chemins relatifs.
fn files(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                out.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }

    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

const LABELS: &str = "Comfort examples in 1080×1920";
const BIGGER: &str = "Comfort examples in 1080×1920: title 110–150 px, subtitle 56–72 px, label 48–54 px. Below 48 px at this scale, check readability. [BRINGHURST · heuristic]";

#[test]
fn proposing_writes_only_the_proposals() {
    let dir = tempfile::tempdir().unwrap();
    let p = propose(dir.path(), draft(LABELS, BIGGER)).unwrap();

    assert_eq!((p.id, p.status), (1, Status::Pending));
    assert_eq!(files(dir.path()), ["skills/PROPOSALS.md"]);
    assert_eq!(list(dir.path()), [p]);
}

#[test]
fn proposals_are_checked() {
    let dir = tempfile::tempdir().unwrap();
    let refused = |d: Draft| propose(dir.path(), d).unwrap_err();

    assert!(refused(Draft {
        skill: "nope".into(),
        ..draft(LABELS, BIGGER)
    })
    .contains("unknown skill"));
    assert!(refused(draft("no such rule", BIGGER)).contains("no rule"));
    assert!(refused(draft("", "")).contains("give the rule"));
    assert!(refused(draft(LABELS, "Bigger labels")).contains("source"));
    assert!(refused(draft(LABELS, "Bigger labels [NOPE · heuristic]")).contains("unknown source"));
    assert!(refused(draft(LABELS, "Bigger labels [CREATOR · standard]")).contains("at most"));

    // Une règle « standard » ne change qu'avec sa source.
    let contrast = refused(draft("Text contrast ≥ 4.5:1", BIGGER));
    assert!(contrast.contains("standard rule"), "{contrast}");

    let limit = Draft {
        limit: Some("min_text_px=abc".into()),
        ..draft(LABELS, BIGGER)
    };
    assert!(refused(limit).contains("number"));
    assert!(files(dir.path()).is_empty());
}

#[test]
fn accepting_writes_the_override_the_changelog_and_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let with_limit = Draft {
        limit: Some("min_text_px=48".into()),
        ..draft(LABELS, BIGGER)
    };
    let p = propose(dir.path(), with_limit).unwrap();
    assert_eq!(limits_of(dir.path(), &p).unwrap().min_text_px, 48.0);
    assert_eq!(current_limits(dir.path()).min_text_px, 42.0);

    let done = accept(dir.path(), p.id, "92 → 88").unwrap();
    assert_eq!(done.status, Status::Accepted);
    assert!(done.decision.contains("1.0.1"));

    let skill = std::fs::read_to_string(local_path(dir.path(), "typo-color")).unwrap();
    assert!(skill.contains("version: 1.0.1"));
    assert!(skill.contains("Below 48 px at this scale, check readability"));
    assert!(!skill.contains("Below 42 px at this scale"));

    let changelog = std::fs::read_to_string(dir.path().join("skills/CHANGELOG.md")).unwrap();
    assert!(changelog.contains("typo-color 1.0.1") && changelog.contains("92 → 88"));
    assert_eq!(current_limits(dir.path()).min_text_px, 48.0);

    // Déjà décidée.
    assert!(accept(dir.path(), p.id, "").is_err());
    assert_eq!(
        files(dir.path()),
        [
            "skills/CHANGELOG.md",
            "skills/PROPOSALS.md",
            "skills/limits.json",
            "skills/typo-color/SKILL.md"
        ]
    );
}

#[test]
fn versions_follow_semver() {
    let dir = tempfile::tempdir().unwrap();
    let version = || {
        let text = std::fs::read_to_string(local_path(dir.path(), "typo-color")).unwrap();
        field(&text, "version").unwrap().to_string()
    };

    // Une règle ajoutée : mineure ; sa source rejoint l'en-tête.
    let added = "Numbers get their unit in the same size. [CREATOR · heuristic]";
    let p = propose(dir.path(), draft("", added)).unwrap();
    accept(dir.path(), p.id, "").unwrap();
    assert_eq!(version(), "1.1.0");
    let text = std::fs::read_to_string(local_path(dir.path(), "typo-color")).unwrap();
    assert!(text.contains("CREATOR]"), "{text}");
    assert!(rules_of(&text).last().unwrap().starts_with("- Numbers"));

    // Une règle retirée : majeure.
    let p = propose(dir.path(), draft("Margins: 8% of the width", "")).unwrap();
    accept(dir.path(), p.id, "").unwrap();
    assert_eq!(version(), "2.0.0");
    assert!(
        !std::fs::read_to_string(local_path(dir.path(), "typo-color"))
            .unwrap()
            .contains("Margins")
    );
}

#[test]
fn a_refused_change_is_not_proposed_again() {
    let dir = tempfile::tempdir().unwrap();
    let p = propose(dir.path(), draft(LABELS, BIGGER)).unwrap();
    refuse(dir.path(), p.id, "48 px eats the room of the titles").unwrap();

    let again = propose(dir.path(), draft(LABELS, BIGGER)).unwrap_err();
    assert!(again.contains("48 px eats the room"), "{again}");
    assert!(!local_path(dir.path(), "typo-color").exists());
}

#[test]
fn three_changes_then_export() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..4 {
        let change = format!("Rule number {i}. [CREATOR · heuristic]");
        propose(dir.path(), draft("", &change)).unwrap();
    }

    for id in 1..=3 {
        accept(dir.path(), id, "").unwrap();
    }
    assert!(accept(dir.path(), 4, "").unwrap_err().contains("export"));

    let patch = std::fs::read_to_string(export(dir.path()).unwrap()).unwrap();
    assert!(patch.contains("+++ b/crates/kadra-mcp/skills/typo-color/SKILL.md"));
    assert!(patch.contains("+- Rule number 2. [CREATOR · heuristic]"));
    assert!(list(dir.path())
        .iter()
        .take(3)
        .all(|p| p.status == Status::Exported));

    accept(dir.path(), 4, "").unwrap();
}

#[test]
fn today_is_a_date() {
    let date = today();
    assert_eq!(date.len(), 10);
    assert!(date.starts_with("20"), "{date}");
}

#[test]
fn rule_id_survives_rewording() {
    let dir = tempfile::tempdir().unwrap();
    let p = propose(dir.path(), draft("typo-color-4", BIGGER)).unwrap();
    accept(dir.path(), p.id, "").unwrap();
    let text = current(dir.path(), "typo-color").unwrap();
    assert!(find_rule(&text, "typo-color-4").unwrap().contains("48–54"));
}

#[test]
fn patch_replays_on_clean_sources() {
    let dir = tempfile::tempdir().unwrap();
    let draft = Draft {
        limit: Some("voice_margin_db=9".into()),
        ..draft(LABELS, BIGGER)
    };
    let p = propose(dir.path(), draft).unwrap();
    accept(dir.path(), p.id, "").unwrap();
    let patch = std::fs::read_to_string(export(dir.path()).unwrap()).unwrap();
    let files: Vec<_> = patch.split("--- a/").skip(1).collect();
    assert_eq!(files.len(), 2);
    for file in files {
        let mut lines = file.lines();
        let path = lines.next().unwrap();
        assert_eq!(lines.next().unwrap(), format!("+++ b/{path}"));
        let header = lines.next().unwrap();
        let clean = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(path),
        )
        .unwrap();
        let old: Vec<_> = lines
            .clone()
            .filter(|l| !l.starts_with('+'))
            .map(|l| &l[1..])
            .collect();
        let new: Vec<_> = lines
            .filter(|l| !l.starts_with('-'))
            .map(|l| &l[1..])
            .collect();
        assert_eq!(old, clean.lines().collect::<Vec<_>>());
        assert_eq!(header, format!("@@ -1,{} +1,{} @@", old.len(), new.len()));
        if path.ends_with(".rs") {
            assert!(new.join("\n").contains("voice_margin_db: 9.0"));
        } else {
            assert_eq!(
                new.join("\n") + "\n",
                current(dir.path(), "typo-color").unwrap()
            );
        }
    }
}
