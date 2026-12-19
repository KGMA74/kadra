//! Affiner les skills : propositions de Claude, décision de l'utilisateur, versions.
//!
//! Tout vit dans le dossier de données, sous `skills/` : `PROPOSALS.md` (les propositions et
//! les décisions, lisibles à la main), les surcharges `<nom>/SKILL.md`, `CHANGELOG.md` et
//! `limits.json` (les seuils de `review_edit` que la règle change).

use std::path::{Path, PathBuf};

use kadra_core::review::Limits;
use serde::Serialize;

use super::{embedded, field, local_path, rules_of, sources_table, SKILLS};

const PROPOSALS: &str = "PROPOSALS.md";
const CHANGELOG: &str = "CHANGELOG.md";
const LIMITS: &str = "limits.json";

/// Au-delà, on ne sait plus quelle règle a amélioré quoi : il faut d'abord exporter.
const MAX_PENDING_CHANGES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Pending,
    Accepted,
    Refused,
    /// Acceptée puis exportée vers le dépôt.
    Exported,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Accepted => "accepted",
            Self::Refused => "refused",
            Self::Exported => "exported",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        [Self::Pending, Self::Accepted, Self::Refused, Self::Exported]
            .into_iter()
            .find(|s| s.name() == text)
    }
}

/// Ce que Claude propose.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub skill: String,
    /// Règle actuelle, ou un morceau qui la désigne ; vide pour en ajouter une.
    pub rule: String,
    /// Nouvelle règle avec sa source, `[ID · niveau]` ; vide pour la retirer.
    pub change: String,
    pub reason: String,
    pub evidence: String,
    /// Seuil de `review_edit` changé avec la règle : `min_text_px=48`.
    pub limit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Proposal {
    pub id: u32,
    pub date: String,
    pub skill: String,
    pub rule: String,
    pub change: String,
    pub reason: String,
    pub evidence: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<String>,
    pub status: Status,
    /// Raison d'un refus, version et notes du banc d'essai d'une acceptation.
    pub decision: String,
}

/// Propositions du dossier de données, les plus anciennes d'abord.
pub fn list(data_dir: &Path) -> Vec<Proposal> {
    let text = std::fs::read_to_string(dir(data_dir).join(PROPOSALS)).unwrap_or_default();
    text.split("\n## ").skip(1).filter_map(parse).collect()
}

/// Inscrit une proposition. N'écrit rien d'autre que `PROPOSALS.md`.
pub fn propose(data_dir: &Path, draft: Draft) -> Result<Proposal, String> {
    let mut draft = Draft {
        skill: draft.skill.trim().trim_start_matches("kadra-").to_string(),
        rule: one_line(&draft.rule),
        change: one_line(&draft.change),
        reason: one_line(&draft.reason),
        evidence: one_line(&draft.evidence),
        limit: draft.limit.map(|l| one_line(&l)).filter(|l| !l.is_empty()),
    };

    let text = current(data_dir, &draft.skill)?;
    if draft.rule.is_empty() && draft.change.is_empty() {
        return Err("give the rule to change or remove, the new rule, or both".into());
    }
    if draft.reason.is_empty() {
        return Err("give the reason: what the user rejected or corrected".into());
    }

    if !draft.rule.is_empty() {
        let line = find_rule(&text, &draft.rule)?;
        // Mémoriser l'identifiant même quand Claude cite le texte courant.
        if let Some(id) = text
            .lines()
            .zip(text.lines().skip(1))
            .find(|(_, next)| next.trim() == line)
            .and_then(|(prev, _)| prev.strip_prefix("<!-- rule:"))
            .and_then(|id| id.strip_suffix(" -->"))
        {
            draft.rule = id.to_string();
        }
        if tag(&line).is_some_and(|(_, level)| level == "standard") {
            return Err(format!(
                "\"{}\" is a standard rule: it changes only when its source does",
                draft.rule
            ));
        }
    }
    if !draft.change.is_empty() {
        check_tag(&draft.change)?;
    }
    if let Some(limit) = &draft.limit {
        limits_with(data_dir, limit)?;
    }

    let proposals = list(data_dir);
    let refused = proposals.iter().find(|p| {
        p.status == Status::Refused
            && p.skill == draft.skill
            && p.rule == draft.rule
            && p.change == draft.change
    });
    if let Some(earlier) = refused {
        return Err(format!(
            "the user already refused this change (proposal {}): {}",
            earlier.id, earlier.decision
        ));
    }

    let proposal = Proposal {
        id: proposals.iter().map(|p| p.id).max().unwrap_or(0) + 1,
        date: today(),
        skill: draft.skill,
        rule: draft.rule,
        change: draft.change,
        reason: draft.reason,
        evidence: draft.evidence,
        limit: draft.limit,
        status: Status::Pending,
        decision: String::new(),
    };

    let mut all = proposals;
    all.push(proposal.clone());
    write_all(data_dir, &all)?;

    Ok(proposal)
}

/// Seuils actuels, avec celui que change la proposition.
pub fn limits_of(data_dir: &Path, proposal: &Proposal) -> Result<Limits, String> {
    match &proposal.limit {
        Some(limit) => limits_with(data_dir, limit),
        None => Ok(current_limits(data_dir)),
    }
}

pub fn current_limits(data_dir: &Path) -> Limits {
    std::fs::read(dir(data_dir).join(LIMITS))
        .ok()
        .and_then(|json| serde_json::from_slice(&json).ok())
        .unwrap_or_default()
}

/// Applique la règle : surcharge du skill, version, CHANGELOG et seuil. `bench` : notes du
/// banc d'essai avant et après, à garder avec la décision.
pub fn accept(data_dir: &Path, id: u32, bench: &str) -> Result<Proposal, String> {
    let mut all = list(data_dir);
    let waiting = all.iter().filter(|p| p.status == Status::Accepted).count();
    if waiting >= MAX_PENDING_CHANGES {
        return Err(format!(
            "{waiting} accepted changes are not exported yet: export the skills before \
             changing more rules, or the bench can no longer tell what helped"
        ));
    }

    let proposal = pending(&mut all, id)?;
    let text = current(data_dir, &proposal.skill)?;
    let (changed, bump) = apply(&text, proposal)?;
    let version = field(&text, "version").unwrap_or("1.0.0");
    let version = bumped(version, bump);
    let changed = changed.replacen(
        &format!("version: {}", field(&text, "version").unwrap_or_default()),
        &format!("version: {version}"),
        1,
    );

    let file = local_path(data_dir, &proposal.skill);
    write(&file, &changed)?;

    if let Some(limit) = &proposal.limit {
        let limits = limits_with(data_dir, limit)?;
        let json = serde_json::to_string_pretty(&limits).map_err(|e| e.to_string())?;
        write(&dir(data_dir).join(LIMITS), &json)?;
    }

    proposal.status = Status::Accepted;
    proposal.decision = format!("version {version}; bench {bench}");
    let accepted = proposal.clone();
    changelog(data_dir, &accepted, &version, bench)?;
    write_all(data_dir, &all)?;

    Ok(accepted)
}

/// Refusée : la raison reste, pour ne pas reproposer la même chose.
pub fn refuse(data_dir: &Path, id: u32, reason: &str) -> Result<Proposal, String> {
    let mut all = list(data_dir);
    let proposal = pending(&mut all, id)?;
    proposal.status = Status::Refused;
    proposal.decision = one_line(reason);
    let refused = proposal.clone();
    write_all(data_dir, &all)?;

    Ok(refused)
}

/// Patch des surcharges, à appliquer au dépôt (`git apply`) quand une règle a fait ses
/// preuves. Les propositions acceptées passent « exportées ».
pub fn export(data_dir: &Path) -> Result<PathBuf, String> {
    let mut patch = String::from(
        "Kadra skills refined locally. Apply from the repository root with `git apply`.\n",
    );

    let limits = current_limits(data_dir);
    if limits != Limits::default() {
        // Reproduire les seuils dans la même copie propre que les skills.
        let path = "crates/kadra-core/src/review/defaults.rs";
        let source = include_str!("../../../kadra-core/src/review/defaults.rs");
        let values = serde_json::to_value(limits).map_err(|e| e.to_string())?;
        let old = serde_json::to_value(Limits::default()).map_err(|e| e.to_string())?;
        let n = source.lines().count();
        patch.push_str(&format!(
            "--- a/{path}\n+++ b/{path}\n@@ -1,{n} +1,{n} @@\n"
        ));
        for line in source.lines() {
            let name = line.trim().split(':').next().unwrap_or_default();
            if values[name] != old[name] {
                patch.push_str(&format!(
                    "-{line}\n+            {name}: {},\n",
                    values[name]
                ));
            } else {
                patch.push_str(&format!(" {line}\n"));
            }
        }
    }

    for (name, original) in SKILLS {
        let Ok(local) = std::fs::read_to_string(local_path(data_dir, name)) else {
            continue;
        };
        if local == original {
            continue;
        }

        let path = format!("crates/kadra-mcp/skills/{name}/SKILL.md");
        let (old, new): (Vec<&str>, Vec<&str>) =
            (original.lines().collect(), local.lines().collect());
        patch.push_str(&format!("--- a/{path}\n+++ b/{path}\n"));
        patch.push_str(&format!("@@ -1,{} +1,{} @@\n", old.len(), new.len()));
        old.iter().for_each(|l| patch.push_str(&format!("-{l}\n")));
        new.iter().for_each(|l| patch.push_str(&format!("+{l}\n")));
    }

    let file = dir(data_dir).join(format!("export-{}.patch", today()));
    write(&file, &patch)?;

    let mut all = list(data_dir);
    for proposal in all.iter_mut().filter(|p| p.status == Status::Accepted) {
        proposal.status = Status::Exported;
    }
    write_all(data_dir, &all)?;

    Ok(file)
}

// --- Règles ------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bump {
    Patch,
    Minor,
    Major,
}

/// Texte du skill changé, et l'ampleur du changement.
fn apply(text: &str, proposal: &Proposal) -> Result<(String, Bump), String> {
    let lines: Vec<&str> = text.lines().collect();
    let rules = rules_of(text);

    let (mut out, bump): (Vec<String>, Bump) =
        match (proposal.rule.is_empty(), proposal.change.is_empty()) {
            // Nouvelle règle, à la fin de la section.
            (true, false) => {
                let last = rules.last().ok_or("this skill has no rules section")?;
                let at = lines
                    .iter()
                    .position(|l| l.trim() == *last)
                    .ok_or("rules not found")?;
                let next = numbered(last)
                    .map(|n| format!("{}. ", n + 1))
                    .unwrap_or("- ".into());
                let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
                out.insert(at + 1, format!("<!-- rule:local-{} -->", proposal.id));
                out.insert(at + 2, format!("{next}{}", proposal.change));
                (out, Bump::Minor)
            }

            (false, remove) => {
                let line = find_rule(text, &proposal.rule)?;
                let at = lines
                    .iter()
                    .position(|l| l.trim() == line)
                    .ok_or("rule not found")?;
                let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
                if remove {
                    out.remove(at);
                    if at > 0 && out[at - 1].starts_with("<!-- rule:") {
                        out.remove(at - 1);
                    }
                    (out, Bump::Major)
                } else {
                    let prefix = match numbered(&line) {
                        Some(n) => format!("{n}. "),
                        None => "- ".into(),
                    };
                    out[at] = format!("{prefix}{}", proposal.change);
                    (out, Bump::Patch)
                }
            }

            (true, true) => return Err("nothing to change".into()),
        };

    // La source de la nouvelle règle rejoint la liste de l'en-tête.
    if let Some((id, _)) = tag(&proposal.change) {
        let listed = field(text, "sources").unwrap_or_default().to_string();
        if !listed.contains(&id) {
            let more = listed.trim_end_matches(']').to_string() + &format!(", {id}]");
            if let Some(line) = out.iter_mut().find(|l| l.starts_with("sources:")) {
                *line = format!("sources: {more}");
            }
        }
    }

    let mut changed = out.join("\n");
    changed.push('\n');
    Ok((changed, bump))
}

/// La ligne de règle que désigne `rule` : une seule doit lui correspondre.
fn find_rule(text: &str, rule: &str) -> Result<String, String> {
    let wanted = untagged(rule);
    let marker = format!("<!-- rule:{wanted} -->");
    if let Some((_, tail)) = text.split_once(&marker) {
        return tail
            .trim_start()
            .lines()
            .next()
            .map(String::from)
            .ok_or_else(|| "rule not found".into());
    }
    let found: Vec<&str> = rules_of(text)
        .into_iter()
        .filter(|line| line.contains(wanted.as_str()))
        .collect();

    match found.as_slice() {
        [line] => Ok((*line).to_string()),
        [] => {
            // Citations des règles remplacées au lot 2.
            let old: std::collections::BTreeMap<String, String> =
                serde_json::from_str(include_str!("legacy.json")).map_err(|e| e.to_string())?;
            let mut ids = old.iter().filter(|(id, line)| {
                line.contains(&wanted) && text.contains(&format!("<!-- rule:{id} -->"))
            });
            if let (Some((id, _)), None) = (ids.next(), ids.next()) {
                return find_rule(text, id);
            }
            Err(format!("no rule of this skill contains {wanted}"))
        }
        _ => Err(format!(
            "several rules contain \"{wanted}\": quote more of it"
        )),
    }
}

fn check_tag(rule: &str) -> Result<(), String> {
    let (id, level) = tag(rule).ok_or("end the new rule with its source: [ID · level]")?;
    let sources = sources_table();
    let (_, max) = sources
        .iter()
        .find(|(known, _)| *known == id)
        .ok_or(format!("unknown source {id}: see skill://kadra/SOURCES.md"))?;

    let rank = |l: &str| {
        ["standard", "reference", "heuristic"]
            .iter()
            .position(|x| *x == l)
    };
    match (rank(&level), rank(max)) {
        (Some(level), Some(max)) if level >= max => Ok(()),
        (Some(_), _) => Err(format!("{id} supports {max} rules at most, not {level}")),
        _ => Err(format!(
            "unknown level {level}: standard, reference or heuristic"
        )),
    }
}

/// `[ID · niveau]` à la fin d'une règle.
fn tag(rule: &str) -> Option<(String, String)> {
    let (_, tag) = rule.trim().rsplit_once('[')?;
    let (id, level) = tag.strip_suffix(']')?.split_once(" · ")?;
    Some((id.trim().to_string(), level.trim().to_string()))
}

/// La règle sans sa puce, son numéro ni sa source.
fn untagged(rule: &str) -> String {
    let rule = rule.trim().trim_start_matches("- ");
    let rule = match rule.split_once(". ") {
        Some((n, rest)) if n.parse::<u32>().is_ok() => rest,
        _ => rule,
    };

    match rule.rsplit_once(" [") {
        Some((text, _)) if tag(rule).is_some() => text.trim().to_string(),
        _ => rule.trim().to_string(),
    }
}

fn numbered(line: &str) -> Option<u32> {
    line.split_once(". ")?.0.parse().ok()
}

fn bumped(version: &str, bump: Bump) -> String {
    let parts: Vec<u32> = version.split('.').filter_map(|p| p.parse().ok()).collect();
    let (major, minor, patch) = match parts.as_slice() {
        [a, b, c] => (*a, *b, *c),
        _ => (1, 0, 0),
    };

    match bump {
        Bump::Major => format!("{}.0.0", major + 1),
        Bump::Minor => format!("{major}.{}.0", minor + 1),
        Bump::Patch => format!("{major}.{minor}.{}", patch + 1),
    }
}

fn limits_with(data_dir: &Path, limit: &str) -> Result<Limits, String> {
    let (name, value) = limit
        .split_once('=')
        .ok_or("write the limit as name=value, for example min_text_px=48")?;
    let value: f64 = value
        .trim()
        .parse()
        .map_err(|_| format!("{value} is not a number"))?;

    let mut json = serde_json::to_value(current_limits(data_dir)).map_err(|e| e.to_string())?;
    let slot = json
        .get_mut(name.trim())
        .ok_or(format!("unknown limit {name}"))?;
    *slot = if slot.is_u64() {
        serde_json::json!(value.round().max(0.0) as u64)
    } else {
        serde_json::json!(value)
    };

    serde_json::from_value(json).map_err(|e| e.to_string())
}

// --- Fichiers ----------------------------------------------------------------

fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("skills")
}

/// Texte en vigueur d'un skill : la surcharge, sinon la version livrée.
fn current(data_dir: &Path, skill: &str) -> Result<String, String> {
    let embedded = embedded(skill).ok_or(format!(
        "unknown skill {skill}: direction, motion, typo-color, captions, audio or review"
    ))?;

    Ok(std::fs::read_to_string(local_path(data_dir, skill))
        .ok()
        .filter(|t| t.starts_with("---"))
        .unwrap_or_else(|| embedded.to_string()))
}

fn pending(all: &mut [Proposal], id: u32) -> Result<&mut Proposal, String> {
    let proposal = all
        .iter_mut()
        .find(|p| p.id == id)
        .ok_or(format!("no proposal {id}"))?;

    match proposal.status {
        Status::Pending => Ok(proposal),
        status => Err(format!("proposal {id} is already {}", status.name())),
    }
}

fn changelog(data_dir: &Path, p: &Proposal, version: &str, bench: &str) -> Result<(), String> {
    let file = dir(data_dir).join(CHANGELOG);
    let mut text =
        std::fs::read_to_string(&file).unwrap_or_else(|_| "# Local changes to the skills\n".into());

    let what = match (p.rule.is_empty(), p.change.is_empty()) {
        (true, _) => format!("added \"{}\"", p.change),
        (false, true) => format!("removed \"{}\"", p.rule),
        (false, false) => format!("\"{}\" became \"{}\"", p.rule, p.change),
    };
    text.push_str(&format!(
        "\n## {} · {} {version}\n- {what}\n- reason: {}\n- evidence: {}\n- bench: {bench}\n",
        p.date, p.skill, p.reason, p.evidence
    ));

    write(&file, &text)
}

fn write_all(data_dir: &Path, all: &[Proposal]) -> Result<(), String> {
    let mut text = String::from(
        "# Proposed changes to the skills\n\nWritten by Claude (propose_skill_change), decided \
         by the user in Kadra. A refused change keeps its reason, so it is not proposed again.\n",
    );

    for p in all {
        text.push_str(&format!(
            "\n## {} · {} · {}\n- date: {}\n- rule: {}\n- change: {}\n- reason: {}\n- \
             evidence: {}\n",
            p.id,
            p.skill,
            p.status.name(),
            p.date,
            p.rule,
            p.change,
            p.reason,
            p.evidence
        ));
        if let Some(limit) = &p.limit {
            text.push_str(&format!("- limit: {limit}\n"));
        }
        if !p.decision.is_empty() {
            text.push_str(&format!("- decision: {}\n", p.decision));
        }
    }

    write(&dir(data_dir).join(PROPOSALS), &text)
}

fn parse(section: &str) -> Option<Proposal> {
    let mut lines = section.lines();
    let head: Vec<&str> = lines.next()?.split(" · ").map(str::trim).collect();
    let [id, skill, status] = head.as_slice() else {
        return None;
    };

    let mut fields = std::collections::HashMap::new();
    for line in lines {
        if let Some((key, value)) = line.strip_prefix("- ").and_then(|l| l.split_once(": ")) {
            fields.insert(key, value.trim().to_string());
        }
        if line.strip_prefix("- ").is_some_and(|l| l.ends_with(':')) {
            let key = line.trim_start_matches("- ").trim_end_matches(':');
            fields.insert(key, String::new());
        }
    }

    let get = |key: &str| fields.get(key).cloned().unwrap_or_default();
    Some(Proposal {
        id: id.parse().ok()?,
        date: get("date"),
        skill: (*skill).to_string(),
        rule: get("rule"),
        change: get("change"),
        reason: get("reason"),
        evidence: get("evidence"),
        limit: fields.get("limit").cloned(),
        status: Status::parse(status)?,
        decision: get("decision"),
    })
}

fn write(file: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, text).map_err(|e| e.to_string())
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Date du jour, en UTC : `2026-12-17`.
fn today() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);

    // Algorithme de H. Hinnant : jours depuis 1970 vers date civile.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests;
