//! Polices des textes : Arial, et d'autres livrées avec l'application (licences libres).

use crate::{Error, Result};

/// Police par défaut : celle du système.
pub const DEFAULT: &str = "Arial";

pub struct Font {
    pub name: &'static str,

    /// Hauteur d'une ligne, en fraction de la taille : c'est elle que mesure ASS.
    pub line: f64,

    /// Déjà grasse. Le dire évite qu'une version maigre installée sur l'ordinateur passe
    /// devant.
    pub bold: bool,
    pub file: &'static str,
    pub data: &'static [u8],
}

macro_rules! font {
    ($name:literal, $line:literal, $file:literal) => {
        font!($name, $line, $file, false)
    };

    ($name:literal, $line:literal, $file:literal, $bold:literal) => {
        Font {
            name: $name,
            line: $line,
            bold: $bold,
            file: $file,
            data: include_bytes!(concat!("../../../ui/public/fonts/", $file)),
        }
    };
}

pub static BUNDLED: [Font; 13] = [
    font!("Poppins", 1.7620, "Poppins-Bold.ttf", true),
    font!("Montserrat", 1.5620, "Montserrat-Bold.ttf", true),
    font!("Inter", 1.2100, "Inter-Bold.ttf", true),
    font!("Bebas Neue", 1.3000, "BebasNeue-Regular.ttf"),
    font!("Titan One", 1.1450, "TitanOne-Regular.ttf"),
    font!("Archivo Black", 1.3470, "ArchivoBlack-Regular.ttf"),
    font!("Lilita One", 1.1430, "LilitaOne-Regular.ttf"),
    font!("Russo One", 1.2050, "RussoOne-Regular.ttf"),
    font!("Luckiest Guy", 1.2256, "LuckiestGuy-Regular.ttf"),
    font!("Abril Fatface", 1.3490, "AbrilFatface-Regular.ttf"),
    font!("Permanent Marker", 1.4268, "PermanentMarker-Regular.ttf"),
    font!("Special Elite", 1.0000, "SpecialElite-Regular.ttf"),
    font!("Caveat Brush", 1.2600, "CaveatBrush-Regular.ttf"),
];

pub fn bundled(name: &str) -> Option<&'static Font> {
    BUNDLED.iter().find(|font| font.name == name)
}

/// Graisse à demander : les autres polices livrées n'en ont qu'une, qu'engraisser
/// déformerait.
pub fn is_bold(name: &str) -> bool {
    bundled(name).map_or(name == DEFAULT, |font| font.bold)
}

pub fn line_height(name: &str) -> f64 {
    bundled(name).map_or(1.117, |font| font.line)
}

/// Seconde graisse de Poppins, pour les scènes : les textes du montage n'en ont qu'une.
static MEDIUM: &[u8] = include_bytes!("../../../ui/public/fonts/Poppins-Medium.ttf");

/// Police d'une scène. « Poppins-Bold » et « Poppins » désignent la même.
pub fn scene_font(name: &str) -> Option<&'static [u8]> {
    let name = name.trim().replace('-', " ");
    if name == "Poppins Medium" {
        return Some(MEDIUM);
    }

    let name = name.trim_end_matches(" Bold").trim_end_matches(" Regular");
    // Arial n'est pas livrée : celle qui lui ressemble le plus.
    let name = if name == DEFAULT { "Inter" } else { name };
    bundled(name).map(|font| font.data)
}

pub fn check_scene(name: &str) -> Result<()> {
    if scene_font(name).is_some() {
        return Ok(());
    }

    let names: Vec<&str> = BUNDLED.iter().map(|font| font.name).collect();
    Err(Error::invalid(format!(
        "police inconnue : {name} (possibles : {}, Poppins Medium)",
        names.join(", ")
    )))
}

pub fn check(name: &str) -> Result<()> {
    if name == DEFAULT || bundled(name).is_some() {
        return Ok(());
    }

    let names: Vec<&str> = BUNDLED.iter().map(|font| font.name).collect();
    Err(Error::invalid(format!(
        "police inconnue : {name} (possibles : {DEFAULT}, {})",
        names.join(", ")
    )))
}
