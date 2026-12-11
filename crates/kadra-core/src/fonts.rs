//! Polices des textes : Arial, et d'autres livrées avec l'application (licences libres).

use crate::{Error, Result};

/// Police par défaut : celle du système.
pub const DEFAULT: &str = "Arial";

pub struct Font {
    pub name: &'static str,

    /// Hauteur d'une ligne, en fraction de la taille : c'est elle que mesure ASS.
    pub line: f64,
    pub file: &'static str,
    pub data: &'static [u8],
}

macro_rules! font {
    ($name:literal, $line:literal, $file:literal) => {
        Font {
            name: $name,
            line: $line,
            file: $file,
            data: include_bytes!(concat!("../../../ui/public/fonts/", $file)),
        }
    };
}

pub static BUNDLED: [Font; 10] = [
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

pub fn line_height(name: &str) -> f64 {
    bundled(name).map_or(1.117, |font| font.line)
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
