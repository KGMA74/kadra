//! Modèles de projets : format, pistes, textes et texte du prompteur, sans les médias.
//!
//! Trois modèles sont livrés, écrits dans la langue de l'interface ; ceux de
//! l'utilisateur sont des projets allégés, un fichier JSON chacun.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    intent::TextPatch,
    model::{Clip, Project, TextStyle, Track, TrackKind, TrackRole},
    paths, storage, Error, Result,
};

/// Préfixe des modèles de l'utilisateur, pour ne jamais les confondre avec les livrés.
const USER: &str = "user:";
const MAX_NAME: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Fr,
    En,
}

impl Lang {
    fn pick(self, fr: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Fr => fr,
            Self::En => en,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TemplateInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub built_in: bool,
    pub width: u32,
    pub height: u32,
    pub texts: usize,
}

impl TemplateInfo {
    fn of(id: String, description: String, built_in: bool, project: &Project) -> Self {
        Self {
            id,
            name: project.name.clone(),
            description,
            built_in,
            width: project.width,
            height: project.height,
            texts: project.tracks.iter().map(|t| t.clips.len()).sum(),
        }
    }
}

/// Modèles livrés et modèles enregistrés dans `dir`.
pub struct Templates {
    dir: PathBuf,
}

impl Templates {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn list(&self, lang: Lang) -> Vec<TemplateInfo> {
        let built_in = BUILT_IN.iter().map(|&id| {
            let (project, description) = built_in(id, lang);
            TemplateInfo::of(id.into(), description.into(), true, &project)
        });

        let mut own: Vec<TemplateInfo> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let stem = path.file_stem()?.to_str()?.to_owned();
                let project = read(&path).ok()?;
                Some(TemplateInfo::of(
                    format!("{USER}{stem}"),
                    String::new(),
                    false,
                    &project,
                ))
            })
            .collect();
        own.sort_by_key(|t| t.name.to_lowercase());

        built_in.chain(own).collect()
    }

    pub fn get(&self, id: &str, lang: Lang) -> Result<Project> {
        match id.strip_prefix(USER) {
            Some(stem) => read(&self.file(stem)?),
            None if BUILT_IN.contains(&id) => Ok(built_in(id, lang).0),
            None => Err(not_found(id)),
        }
    }

    /// Enregistre le projet comme modèle ; un modèle du même nom est remplacé.
    pub fn save(&self, project: &Project, name: &str) -> Result<TemplateInfo> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(Error::invalid(format!(
                "le nom d'un modèle fait de 1 à {MAX_NAME} caractères"
            )));
        }

        let template = from_project(project, name);
        template.validate()?;

        let stem = paths::sanitize_file_stem(name);
        std::fs::create_dir_all(&self.dir)?;
        let target = self.file(&stem)?;
        let temp = target.with_extension("json.tmp");
        std::fs::write(&temp, serde_json::to_vec_pretty(&template)?)?;
        std::fs::rename(&temp, &target)?;

        Ok(TemplateInfo::of(
            format!("{USER}{stem}"),
            String::new(),
            false,
            &template,
        ))
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let stem = id.strip_prefix(USER).ok_or_else(|| not_found(id))?;
        let file = self.file(stem)?;
        if !file.exists() {
            return Err(not_found(id));
        }

        Ok(std::fs::remove_file(file)?)
    }

    /// Fichier d'un modèle : le nom vient de l'interface, il ne doit pas sortir du dossier.
    fn file(&self, stem: &str) -> Result<PathBuf> {
        if stem.is_empty() || paths::sanitize_file_stem(stem) != stem {
            return Err(not_found(stem));
        }

        Ok(self.dir.join(format!("{stem}.json")))
    }
}

fn not_found(id: &str) -> Error {
    Error::invalid(format!("modèle introuvable : {id}"))
}

fn read(path: &Path) -> Result<Project> {
    let project: Project = serde_json::from_slice(&std::fs::read(path)?)?;
    project.validate()?;
    Ok(project)
}

/// Le projet sans ses médias : seuls restent les textes, hors sous-titres.
pub fn from_project(project: &Project, name: &str) -> Project {
    let mut template = project.clone();
    template.name = name.into();
    template.media.clear();
    template.markers.clear();

    for track in &mut template.tracks {
        let captions = track.role == TrackRole::Captions;
        track.clips.retain(|c| c.media_id.is_none() && !captions);

        // Les mots étaient calés sur une voix qui n'est plus là.
        for clip in &mut track.clips {
            if let Some(text) = &mut clip.text {
                text.word_times.clear();
            }
        }
    }

    template
}

/// Crée le projet d'un dossier à partir d'un modèle, avec de nouveaux identifiants.
pub fn create(dir: &Path, template: &Project) -> Result<Project> {
    if storage::project_file(dir).exists() {
        return Err(Error::invalid("ce dossier contient déjà un projet Kadra"));
    }

    let mut project = template.clone();
    project.id = Uuid::new_v4();
    project.name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| template.name.clone());

    for track in &mut project.tracks {
        track.id = Uuid::new_v4();
        track.clips.iter_mut().for_each(|c| c.id = Uuid::new_v4());
    }

    project.validate()?;
    storage::save(dir, &project)?;

    Ok(project)
}

// --- Modèles livrés ---------------------------------------------------------

const BUILT_IN: [&str; 3] = ["tutorial", "top3", "before_after"];

fn built_in(id: &str, lang: Lang) -> (Project, &'static str) {
    let l = |fr, en| lang.pick(fr, en);

    match id {
        "top3" => {
            let mut project = Project::new(l("Top 3", "Top 3"));
            let texts = &mut project.tracks[0].clips;
            texts.push(text(0.0, 2.5, "headline", l("Mon top 3", "My top 3"), 0.2));
            for (n, start) in [(3, 2.5), (2, 7.5), (1, 12.5)] {
                let label = format!("#{n}");
                texts.push(text(start, 5.0, "comic", &label, 0.18));
            }

            project.script = l(
                "Titre : mon top 3 des…\n\nNuméro 3 : …\n\nNuméro 2 : …\n\nEt numéro 1 : …",
                "Title: my top 3…\n\nNumber 3: …\n\nNumber 2: …\n\nAnd number 1: …",
            )
            .into();

            let description = l(
                "Un titre puis trois moments numérotés",
                "A title then three numbered moments",
            );
            (project, description)
        }

        "before_after" => {
            let mut project = Project::new(l("Avant / après", "Before / after"));
            let texts = &mut project.tracks[0].clips;
            texts.push(text(0.0, 4.0, "boxed", l("AVANT", "BEFORE"), 0.15));
            texts.push(text(4.0, 4.0, "boxed", l("APRÈS", "AFTER"), 0.15));

            project.script = l(
                "Avant : ce qui n'allait pas.\n\nAprès : ce qui a changé, et comment.",
                "Before: what was wrong.\n\nAfter: what changed, and how.",
            )
            .into();

            let description = l(
                "Deux moments comparés, avec une étiquette chacun",
                "Two moments compared, each with a label",
            );
            (project, description)
        }

        _ => {
            let mut project = Project::new(l("Tutoriel", "Tutorial"));
            let hook = l("3 astuces pour…", "3 tips to…");
            project.tracks[0]
                .clips
                .push(text(0.0, 3.0, "headline", hook, 0.2));

            let captions = Track::new(TrackKind::Text, TrackRole::Captions, "Sous-titres");
            project.tracks.insert(1, captions);

            project.script = l(
                "Accroche : une phrase qui donne envie de rester.\n\nAstuce 1 : …\n\n\
                 Astuce 2 : …\n\nAstuce 3 : …\n\nAbonne-toi pour la suite.",
                "Hook: one sentence that makes people stay.\n\nTip 1: …\n\nTip 2: …\n\n\
                 Tip 3: …\n\nFollow for more.",
            )
            .into();

            let description = l(
                "Accroche en haut, sous-titres, voix et musique",
                "Hook at the top, captions, voice and music",
            );
            (project, description)
        }
    }
}

fn text(start: f64, duration: f64, preset: &str, content: &str, y: f64) -> Clip {
    let patch = TextPatch {
        preset: Some(preset.into()),
        content: Some(content.into()),
        y: Some(y),
        ..TextPatch::default()
    };

    // Les modèles de style livrés sont connus : `apply` ne peut pas échouer ici.
    let style = patch.apply(TextStyle::default()).unwrap_or_default();
    Clip::text(start, duration, style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_templates_are_valid_in_both_languages() {
        for lang in [Lang::Fr, Lang::En] {
            for id in BUILT_IN {
                let (project, description) = built_in(id, lang);
                project.validate().unwrap();
                assert!(!description.is_empty());
                assert!(project.tracks[0].clips.iter().all(|c| c.text.is_some()));
            }
        }

        let (fr, _) = built_in("before_after", Lang::Fr);
        let (en, _) = built_in("before_after", Lang::En);
        let content = |p: &Project| p.tracks[0].clips[0].text.clone().unwrap().content;
        assert_eq!(content(&fr), "AVANT");
        assert_eq!(content(&en), "BEFORE");
    }

    #[test]
    fn a_saved_template_keeps_texts_but_not_media() {
        let dir = tempfile::tempdir().unwrap();
        let templates = Templates::new(dir.path().join("templates"));

        let (mut project, _) = built_in("tutorial", Lang::Fr);
        let media_id = Uuid::new_v4();
        project.tracks[2]
            .clips
            .push(Clip::of_media(media_id, 0.0, 0.0, 2.0));
        project.tracks[1]
            .clips
            .push(Clip::text(0.0, 1.0, TextStyle::default()));

        let info = templates.save(&project, "  Mon modèle  ").unwrap();
        assert_eq!(info.name, "Mon modèle");
        assert!(!info.built_in);

        let saved = templates.get(&info.id, Lang::Fr).unwrap();
        assert!(saved.media.is_empty());
        assert!(saved.tracks[2].clips.is_empty(), "plus de clip vidéo");
        assert!(saved.tracks[1].clips.is_empty(), "plus de sous-titres");
        assert_eq!(saved.tracks[0].clips.len(), 1, "l'accroche reste");
        assert_eq!(saved.script, project.script);

        let ids: Vec<String> = templates.list(Lang::Fr).into_iter().map(|t| t.id).collect();
        assert_eq!(ids.len(), 4);
        assert_eq!(ids[3], info.id);

        templates.remove(&info.id).unwrap();
        assert_eq!(templates.list(Lang::Fr).len(), 3);
    }

    #[test]
    fn a_template_id_never_leaves_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let templates = Templates::new(dir.path().to_path_buf());

        assert!(templates.get("user:../secret", Lang::Fr).is_err());
        assert!(templates.remove("user:..\\x").is_err());
        assert!(
            templates.remove("tutorial").is_err(),
            "un modèle livré reste"
        );
        assert!(templates.get("nope", Lang::En).is_err());
    }

    #[test]
    fn a_project_is_created_once_with_fresh_ids() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("Ma recette");
        let (template, _) = built_in("top3", Lang::En);

        let project = create(&folder, &template).unwrap();
        assert_eq!(project.name, "Ma recette");
        assert_ne!(project.id, template.id);
        assert_ne!(project.tracks[0].id, template.tracks[0].id);
        assert_eq!(storage::load(&folder).unwrap().tracks[0].clips.len(), 4);

        assert!(
            create(&folder, &template).is_err(),
            "jamais par-dessus un projet"
        );
    }
}
