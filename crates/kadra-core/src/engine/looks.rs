//! Allure des sous-titres : styles enregistrés d'un projet à l'autre, et place libre à
//! l'écran.

use super::*;
use crate::{model::Clip, render::room::Room};

const MAX_NAME: usize = 60;
const MAX_STYLES: usize = 100;

/// Images regardées pour trouver une place libre.
const LOOKS: usize = 10;

/// Style enregistré par l'utilisateur ou par Claude, sans texte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedStyle {
    pub name: String,
    pub style: TextStyle,
}

impl Engine {
    /// Fichier des styles de sous-titres enregistrés.
    pub fn set_styles_file(&self, file: PathBuf) {
        let _ = self.styles_file.set(file);
    }

    /// Dossier des données de Kadra (styles, thèmes, skills), s'il est connu.
    pub fn data_dir(&self) -> Option<PathBuf> {
        Some(self.styles_file.get()?.parent()?.to_path_buf())
    }

    pub fn caption_styles(&self) -> Result<Vec<SavedStyle>> {
        let Some(file) = self.styles_file.get() else {
            return Ok(Vec::new());
        };

        match std::fs::read(file) {
            Ok(json) => Ok(serde_json::from_slice(&json)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error.into()),
        }
    }

    /// Enregistre l'allure des sous-titres du montage.
    pub fn save_caption_style(&self, name: &str) -> Result<SavedStyle> {
        let look = current_look(&self.state().project)
            .ok_or_else(|| Error::invalid("le montage n'a pas de sous-titres"))?;

        self.save_look(name, look)
    }

    /// Enregistre une allure, sans son texte. Le même nom est remplacé.
    pub fn save_look(&self, name: &str, look: TextStyle) -> Result<SavedStyle> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(Error::invalid(format!(
                "le nom d'un style fait de 1 à {MAX_NAME} caractères"
            )));
        }

        if styles::NAMES.contains(&name) {
            return Err(Error::invalid(format!(
                "« {name} » est un modèle livré : choisis un autre nom"
            )));
        }

        let saved = SavedStyle {
            name: name.into(),
            style: TextStyle {
                content: String::new(),
                word_times: Vec::new(),
                ..look
            },
        };

        let mut all = self.caption_styles()?;
        all.retain(|s| !same_name(&s.name, name));
        if all.len() >= MAX_STYLES {
            return Err(Error::invalid(format!(
                "{MAX_STYLES} styles enregistrés au plus"
            )));
        }
        all.push(saved.clone());
        self.write_styles(&all)?;

        Ok(saved)
    }

    /// Oublie un style enregistré. Les sous-titres qui l'ont déjà ne changent pas.
    pub fn remove_caption_style(&self, name: &str) -> Result<()> {
        let mut all = self.caption_styles()?;
        all.retain(|s| !same_name(&s.name, name.trim()));

        self.write_styles(&all)
    }

    fn write_styles(&self, all: &[SavedStyle]) -> Result<()> {
        let Some(file) = self.styles_file.get() else {
            return Err(Error::invalid("aucun dossier pour les styles"));
        };

        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }

        let temp = file.with_extension("json.tmp");
        std::fs::write(&temp, serde_json::to_vec_pretty(all)?)?;
        std::fs::rename(&temp, file)?;

        Ok(())
    }

    /// Style enregistré, ou modèle livré.
    pub fn caption_look(&self, name: &str) -> Result<TextStyle> {
        let name = name.trim();
        let saved = self.caption_styles()?;

        if let Some(found) = saved.iter().find(|s| same_name(&s.name, name)) {
            return Ok(found.style.clone());
        }

        if styles::NAMES.contains(&name) {
            return styles::preset(name)?.apply(TextStyle::default());
        }

        let known: Vec<&str> = saved
            .iter()
            .map(|s| s.name.as_str())
            .chain(styles::NAMES)
            .collect();

        Err(Error::invalid(format!(
            "style de sous-titres inconnu : {name} (possibles : {})",
            known.join(", ")
        )))
    }

    /// Change l'allure des sous-titres sans toucher à leur texte ni à leurs temps.
    pub fn restyle_captions(&self, look: &TextStyle, origin: Origin) -> Result<usize> {
        let mut clips = caption_clips(&self.state().project);
        if clips.is_empty() {
            return Err(Error::invalid("le montage n'a pas de sous-titres"));
        }

        for text in clips.iter_mut().filter_map(|c| c.text.as_mut()) {
            *text = TextStyle {
                content: std::mem::take(&mut text.content),
                word_times: std::mem::take(&mut text.word_times),
                ..look.clone()
            };
        }

        let count = clips.len();
        self.change(|editor| {
            let command = Box::new(SetCaptions::new(clips));
            editor.history.execute(&mut editor.project, command, origin)
        })?;

        Ok(count)
    }

    /// Déplace les sous-titres là où ils couvrent le moins ce qui est à l'écran.
    pub async fn clear_captions(&self, origin: Origin) -> Result<Room> {
        let captions = self.captions();
        let room = self.free_caption_height(&captions, None).await?;

        if let Some(look) = captions.into_iter().find_map(|c| c.text) {
            self.restyle_captions(&TextStyle { y: room.y, ..look }, origin)?;
        }

        Ok(room)
    }

    /// Hauteur où les sous-titres couvrent le moins ce qui est déjà à l'écran. `clips` :
    /// ceux qu'on s'apprête à poser. `bottom` : jusqu'où ils peuvent descendre.
    pub async fn free_caption_height(&self, clips: &[Clip], bottom: Option<f64>) -> Result<Room> {
        let bottom = bottom.unwrap_or(render::room::BOTTOM);
        let (dir, mut project) = self.snapshot();
        let Some(style) = clips.iter().find_map(|c| c.text.as_ref()) else {
            return Err(Error::invalid("le montage n'a pas de sous-titres"));
        };

        // Les sous-titres actuels ne comptent pas comme un obstacle.
        for track in &mut project.tracks {
            track.muted |= track.role == TrackRole::Captions;
        }

        let step = clips.len().div_ceil(LOOKS).max(1);
        let times: Vec<f64> = clips
            .iter()
            .step_by(step)
            .map(|c| (c.start + c.end()) / 2.0)
            .collect();

        let height = tallest(clips, f64::from(project.width)) / f64::from(project.height);
        render::room::free_height(
            &self.ffmpeg,
            &project,
            &dir,
            &times,
            height,
            style.y,
            bottom,
        )
        .await
    }

    /// Sous-titres posés en ce moment.
    pub fn captions(&self) -> Vec<Clip> {
        caption_clips(&self.state().project)
    }
}

/// Allure des sous-titres du montage.
pub(super) fn current_look(project: &Project) -> Option<TextStyle> {
    caption_clips(project).into_iter().find_map(|c| c.text)
}

pub(super) fn captions_locked(project: &Project) -> bool {
    project
        .tracks
        .iter()
        .any(|t| t.role == TrackRole::Captions && t.locked)
}

pub(super) fn caption_clips(project: &Project) -> Vec<Clip> {
    project
        .tracks
        .iter()
        .filter(|t| t.role == TrackRole::Captions)
        .flat_map(|t| t.clips.iter().cloned())
        .collect()
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Hauteur en pixels du plus grand sous-titre, à peu près : les lettres sont larges d'une
/// demi-taille.
fn tallest(clips: &[Clip], width: f64) -> f64 {
    clips
        .iter()
        .filter_map(|c| c.text.as_ref())
        .map(|text| {
            let lines: f64 = text
                .content
                .lines()
                .map(|line| {
                    let long = line.chars().count() as f64 * text.size * 0.55;
                    (long / (width * 0.9)).ceil().max(1.0)
                })
                .sum();

            lines * text.size * 1.25 + 2.0 * text.outline
        })
        .fold(0.0, f64::max)
}
