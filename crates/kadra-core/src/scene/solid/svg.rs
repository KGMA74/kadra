//! Logos : les tracés d'un dessin SVG, avec leurs couleurs.

use tiny_skia::{FillRule, Path};
use usvg::{ImageHrefResolver, Node, Options, Paint, Tree};

use super::super::pen::Rgba;
use crate::{Error, Result};

/// Taille d'un dessin, écrit dans la scène ou lu dans un fichier.
pub const MAX_LENGTH: usize = 1_000_000;

const MAX_SHAPES: usize = 200;

/// Ce qui est presque invisible n'a pas d'épaisseur.
const FAINT: f32 = 0.05;

/// Tracé d'un dessin, à sa place.
pub struct Drawn {
    pub path: Path,
    pub rule: FillRule,
    pub color: Rgba,
}

/// Tracés d'un dessin SVG complet, dans l'ordre où ils se recouvrent.
pub fn read(source: &str) -> Result<Vec<Drawn>> {
    if source.len() > MAX_LENGTH {
        return Err(Error::invalid("un dessin SVG fait 1 Mo au plus"));
    }

    // Un dessin ne lit aucun autre fichier.
    let options = Options {
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Options::default()
    };
    let tree = Tree::from_str(source, &options)
        .map_err(|error| Error::invalid(format!("dessin SVG illisible : {error}")))?;

    let mut drawn = Vec::new();
    gather(tree.root().children(), &mut drawn);
    if drawn.is_empty() {
        return Err(Error::invalid(
            "ce dessin SVG n'a aucun tracé : ses textes doivent être convertis en tracés",
        ));
    }
    if drawn.len() > MAX_SHAPES {
        return Err(Error::invalid(format!(
            "{MAX_SHAPES} tracés au plus dans un dessin SVG"
        )));
    }

    Ok(drawn)
}

/// Contenu de l'attribut `d` d'un tracé.
pub fn read_path(data: &str) -> Result<Vec<Drawn>> {
    let allowed =
        |c: char| c.is_ascii_alphanumeric() || c.is_ascii_whitespace() || "+-.,".contains(c);
    if !data.chars().all(allowed) {
        return Err(Error::invalid(
            "path est le contenu de l'attribut d d'un tracé SVG, par exemple \
             \"M0 0 L100 0 L50 80 Z\"",
        ));
    }

    read(&format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='100'><path d='{data}'/></svg>"
    ))
}

fn gather(nodes: &[Node], drawn: &mut Vec<Drawn>) {
    for node in nodes {
        match node {
            Node::Group(group) if group.opacity().get() > FAINT => {
                gather(group.children(), drawn);
            }
            Node::Path(path) if path.is_visible() => {
                // Un trait seul n'a rien à remplir.
                let wide = |p: &Path| p.bounds().width() > 1e-4 && p.bounds().height() > 1e-4;
                let mut add = |outline: Option<Path>, rule, color| {
                    let placed = outline
                        .and_then(|p| p.transform(path.abs_transform()))
                        .filter(wide);
                    if let (Some(path), Some(color)) = (placed, color) {
                        drawn.push(Drawn { path, rule, color });
                    }
                };

                if let Some(fill) = path.fill().filter(|f| f.opacity().get() > FAINT) {
                    let rule = match fill.rule() {
                        usvg::FillRule::NonZero => FillRule::Winding,
                        usvg::FillRule::EvenOdd => FillRule::EvenOdd,
                    };
                    add(Some(path.data().clone()), rule, color(fill.paint()));
                }
                if let Some(stroke) = path.stroke().filter(|s| s.opacity().get() > FAINT) {
                    let outline = path.data().stroke(&stroke.to_tiny_skia(), 1.0);
                    add(outline, FillRule::Winding, color(stroke.paint()));
                }
            }
            _ => {}
        }
    }
}

/// Couleur d'un tracé ; un dégradé donne sa moyenne.
fn color(paint: &Paint) -> Option<Rgba> {
    let average = |stops: &[usvg::Stop]| -> Option<Rgba> {
        let count = u32::try_from(stops.len()).ok().filter(|count| *count > 0)?;
        let mean = |channel: fn(&usvg::Stop) -> u8| {
            (stops.iter().map(|s| u32::from(channel(s))).sum::<u32>() / count) as u8
        };
        Some([
            mean(|s| s.color().red),
            mean(|s| s.color().green),
            mean(|s| s.color().blue),
            255,
        ])
    };

    match paint {
        Paint::Color(color) => Some([color.red, color.green, color.blue, 255]),
        Paint::LinearGradient(gradient) => average(gradient.stops()),
        Paint::RadialGradient(gradient) => average(gradient.stops()),
        Paint::Pattern(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logos_keep_their_colors() {
        let drawn = read(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
                <defs><linearGradient id="g"><stop stop-color="#000"/><stop offset="1"
                    stop-color="#fff"/></linearGradient></defs>
                <g transform="translate(10 0)"><circle cx="40" cy="50" r="30" fill="#1144ff"/></g>
                <rect width="20" height="20" fill="url(#g)"/>
                <path d="M0 50 H100" stroke="#ff0000" stroke-width="4"/>
                <rect width="10" height="10" fill="none"/>
                <image href="C:/secret.png" width="10" height="10"/>
            </svg>"##,
        )
        .unwrap();

        let colors: Vec<Rgba> = drawn.iter().map(|d| d.color).collect();
        assert_eq!(
            colors,
            [[17, 68, 255, 255], [127, 127, 127, 255], [255, 0, 0, 255]]
        );
        assert!((drawn[0].path.bounds().left() - 20.0).abs() < 0.1);
        assert!((drawn[2].path.bounds().height() - 4.0).abs() < 0.1);
    }

    #[test]
    fn unreadable_drawings_are_refused() {
        let refused = |result: Result<Vec<Drawn>>| match result {
            Err(error) => error.to_string(),
            Ok(_) => panic!("dessin accepté"),
        };
        assert!(refused(read("<svg>")).contains("illisible"));
        assert!(refused(read_path("M0 0'/><image")).contains("attribut d"));
        assert!(refused(read_path("")).contains("aucun tracé"));
        assert_eq!(read_path("M0 0 L100 0 L50 80 Z").unwrap().len(), 1);
    }
}
