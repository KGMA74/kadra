//! Éléments composés : pastille, carte, bouton, téléphone et ce qui tient dans ses écrans.
//!
//! Chacun se dessine centré sur l'origine, dans la taille que donne `size`.

use tiny_skia::{PathBuilder, Point};

use super::{
    motion::ease,
    pen::{blend, ellipse_in_plate, faded, plate, rounded, Ink, Kit, Pen, Rgba, Shadow, WHITE},
    solid::GOLD,
    Align, CardSize, Cvv, Element, NamedSize, Photo, Pill, Shape, Switch, Then,
};

/// Écran d'un téléphone et corps autour.
pub(super) const SCREEN: (f32, f32) = (532.0, 1112.0);
const BODY: (f32, f32) = (560.0, 1140.0);

/// Largeur des éléments posés dans un écran.
pub(super) const CONTENT: f32 = 472.0;

const CARD_SHADOW: Shadow = Shadow {
    blur: 30.0,
    drop: 24.0,
    alpha: 0.55,
};
const PHONE_SHADOW: Shadow = Shadow {
    blur: 36.0,
    drop: 30.0,
    alpha: 0.63,
};
const BUTTON_SHADOW: Shadow = Shadow {
    blur: 20.0,
    drop: 14.0,
    alpha: 0.35,
};

/// Bleu pâle des petits textes sur fond sombre.
const PALE: Rgba = [200, 210, 240, 255];

/// Ce qu'un élément composé doit savoir de l'instant dessiné.
#[derive(Clone, Copy)]
pub(super) struct Moment {
    /// Temps de la scène.
    pub t: f32,
    /// Dans un téléphone, donc sur fond clair.
    pub on_screen: bool,
    /// Option choisie en dernier parmi ses voisines.
    pub picked: bool,
    /// Mis en perspective : son ombre est dessinée à part.
    pub lifted: bool,
}

/// Largeur et hauteur d'un élément composé ; rien pour les autres formes.
pub(super) fn size(kit: &Kit, shape: &Shape, on_screen: bool) -> Option<(f32, f32)> {
    Some(match shape {
        Shape::Chip { text, ok, size } => {
            let mark = if ok.is_some() { 1.5 } else { 0.0 };
            let width = kit.bold(*size, WHITE).width(text);
            (width + (1.7 + mark) * size, 2.2 * size)
        }
        Shape::Badge { .. } => (760.0, 120.0),
        Shape::Button { .. } if on_screen => (450.0, 108.0),
        Shape::Button {
            text, size, then, ..
        } => {
            let size = size.unwrap_or(56.0);
            let ink = kit.bold(size, WHITE);
            let then = then.as_ref().map_or(0.0, |then| ink.width(&then.text));
            (ink.width(text).max(then) + 2.2 * size, 2.3 * size)
        }
        Shape::Card { size, .. } | Shape::CardBack { size, .. } => {
            let width = match size {
                CardSize::Auto => card_width(kit, shape).clamp(780., 4000.),
                CardSize::Named(NamedSize::Large) => 780.0,
                CardSize::Named(NamedSize::Small) => 400.0,
                CardSize::Width(width) => width.clamp(10.0, 4000.0),
            };
            (width, width * 0.63)
        }
        Shape::Stamp { text, size } => {
            let (width, height) = kit.bold(*size, WHITE).block(text);
            (width + 0.8 * size, height + 0.4 * size)
        }
        Shape::Phone { .. } => BODY,
        Shape::CoinFace { size, .. } => (*size, *size),
        Shape::Field { .. } => (CONTENT, 126.0),
        Shape::Option { .. } => (CONTENT, 98.0),
        Shape::ListRow { .. } => (CONTENT, 104.0),
        Shape::Panel { .. } => (CONTENT, 154.0),
        Shape::Success { subtext, .. } => (CONTENT, if subtext.is_some() { 124.0 } else { 100.0 }),
        _ => return None,
    })
}

/// Dessine un élément composé, sauf les écrans du téléphone.
pub(super) fn draw(pen: &mut Pen, element: &Element, now: Moment) {
    let kit = pen.kit;
    let Some((w, h)) = size(kit, &element.shape, now.on_screen) else {
        return;
    };
    let own = element.color.as_deref().map(|color| kit.color(color));
    let color = |name: &str| own.unwrap_or_else(|| kit.color(name));
    let start = element.start();

    match &element.shape {
        Shape::Chip { text, ok, size } => {
            let text_color = kit.color(if now.on_screen { "ink" } else { "text" });
            let fill = own.unwrap_or(faded(text_color, 0.086));
            pen.fill(plate(w, h, h / 2.0), fill);
            pen.stroke(
                plate(w - 2.0, h - 2.0, h / 2.0),
                faded(text_color, 0.235),
                2.0,
            );

            let ink = kit.bold(*size, text_color);
            pen.centred(text, ink, 0.85 * size - w / 2.0, 0.0, Align::Left);
            if let Some(ok) = *ok {
                let disc = kit.color(if ok { "good" } else { "bad" });
                let x = w / 2.0 - 1.1 * size;
                pen.mark(x, 0.0, 0.6 * size, ok, (disc, WHITE));
            }
        }

        Shape::Badge { number, label } => {
            let text_color = kit.color(if now.on_screen { "ink" } else { "text" });
            pen.fill(plate(w, h, h / 2.0), faded(text_color, 0.094));
            pen.stroke(
                plate(w - 2.0, h - 2.0, h / 2.0),
                faded(text_color, 0.235),
                2.0,
            );

            let x = h / 2.0 - w / 2.0;
            pen.fill(PathBuilder::from_circle(x, 0.0, 46.0), color("accent"));
            let number = number.to_string();
            let ink = kit.bold(52.0, kit.color("on_accent")).fit(&number, 72.0);
            pen.centred(&number, ink, x, 0.0, Align::Center);

            let ink = kit.bold(46.0, text_color).fit(label, w - 172.0);
            pen.centred(label, ink, 132.0 - w / 2.0, 0.0, Align::Left);
        }

        Shape::Button {
            text,
            text_color,
            size,
            then,
        } => {
            // Dans un écran clair, un bouton sombre ; ailleurs, la couleur vive.
            let (fill, label) = if now.on_screen {
                ("on_accent", "text")
            } else {
                ("accent", "on_accent")
            };
            let label = kit.color(text_color.as_deref().unwrap_or(label));
            let done = changed(then, start, now.t);
            let after = then.as_ref().map(|then| {
                let name = then.color.as_deref().unwrap_or("good");
                (then.text.as_str(), kit.color(name))
            });
            let fill = after.map_or(color(fill), |(_, to)| blend(color(fill), to, done));

            let radius = kit.theme.button_radius(h);
            if !now.on_screen && !now.lifted {
                pen.shadow((w, h), radius, BUTTON_SHADOW);
            }
            pen.fill(plate(w, h, radius), fill);

            let size = size.unwrap_or(if now.on_screen { 32.0 } else { 56.0 });
            let mut write = |text: &str, color: Rgba, shown: f32| {
                let ink = kit
                    .bold(size, faded(color, shown))
                    .fit(text, w - 1.2 * size);
                pen.centred(text, ink, 0.0, 0.0, Align::Center);
            };
            write(text, label, (1.0 - done * 2.0).max(0.0));
            if let Some((text, _)) = after {
                write(text, WHITE, (done * 2.0 - 1.0).max(0.0));
            }
        }

        Shape::Card { .. } => {
            card_body(pen, own, (w, h), now.lifted);
            card(pen, &element.shape, w, h);
        }

        Shape::CardBack { .. } => {
            card_body(pen, own, (w, h), now.lifted);
            card_back(pen, &element.shape, w, h);
        }

        Shape::CoinFace { text, size, logo } => {
            let logo = logo.as_deref().and_then(|name| kit.files.picture(name));
            coin(pen, (text, logo), *size, own.unwrap_or(GOLD));
        }

        Shape::Stamp { text, size } => {
            let ink = kit.bold(*size, color("bad"));
            let line = size * 0.11;
            pen.stroke(plate(w - line, h - line, size * 0.28), ink.color, line);
            pen.text(text, ink, Align::Center, None);
        }

        Shape::Phone { .. } => {
            if !now.lifted {
                pen.shadow(BODY, 78.0, PHONE_SHADOW);
            }
            pen.fill(
                plate(BODY.0, BODY.1, 78.0),
                own.unwrap_or([14, 16, 22, 255]),
            );
            pen.fill(screen_outline(), kit.color("surface"));
        }

        Shape::Field {
            label,
            value,
            filled,
        } => {
            let (left, top) = (-w / 2.0, -h / 2.0);
            let ink = kit.medium(24.0, kit.color("muted")).fit(label, w - 12.0);
            pen.centred(label, ink, left + 8.0, top + 16.0, Align::Left);

            let box_top = top + 42.0;
            let tall = h - 42.0;
            let outline = rounded(left, box_top, w, tall, 16.0);
            pen.fill(outline.clone(), color("panel"));
            pen.stroke(outline, faded(kit.color("ink"), 0.06), 2.0);

            let shown = match filled {
                None | Some(Switch::Flag(true)) => 1.0,
                Some(Switch::Flag(false)) => 0.0,
                Some(Switch::From(at)) => ((now.t - at.seconds()) / 0.35).clamp(0.0, 1.0),
            };
            let letters = value.chars().count() as f32 * shown;
            let written: String = value.chars().take(letters.ceil() as usize).collect();
            let ink = kit.medium(28.0, kit.color("ink")).fit(value, w - 48.0);
            let middle = box_top + tall / 2.0;
            pen.centred(&written, ink, left + 24.0, middle, Align::Left);
        }

        Shape::Option { name, letter, .. } => {
            let left = -w / 2.0;
            pen.fill(plate(w, h, 18.0), kit.color("panel"));
            let accent = kit.color("accent");
            if now.picked {
                pen.stroke(plate(w - 5.0, h - 5.0, 16.0), accent, 5.0);
            }

            let muted = faded(kit.color("muted"), 0.8);
            let square = own.unwrap_or(muted);
            pen.fill(rounded(left + 22.0, -32.0, 64.0, 64.0, 14.0), square);
            let letter = match letter {
                Some(letter) => letter.to_string(),
                None => name.chars().take(1).collect(),
            };
            let ink = kit.bold(32.0, WHITE).fit(&letter, 50.0);
            pen.centred(&letter, ink, left + 54.0, 0.0, Align::Center);

            let ink = kit.bold(28.0, kit.color("ink")).fit(name, w - 180.0);
            pen.centred(name, ink, left + 106.0, 0.0, Align::Left);

            let x = w / 2.0 - 44.0;
            if now.picked {
                pen.stroke(PathBuilder::from_circle(x, 0.0, 17.0), accent, 4.0);
                pen.fill(PathBuilder::from_circle(x, 0.0, 10.0), accent);
            } else {
                pen.stroke(PathBuilder::from_circle(x, 0.0, 17.0), muted, 3.0);
            }
        }

        Shape::ListRow { .. } => list_row(pen, element, now.t, w, h),

        Shape::Panel {
            title,
            value,
            pill,
            dark,
        } => {
            let dark = dark.unwrap_or(pill.is_some());
            let (fill, small, large) = if dark {
                ("on_accent", PALE, kit.color("text"))
            } else {
                ("panel", kit.color("muted"), kit.color("ink"))
            };
            pen.fill(plate(w, h, kit.theme.radius.panel), color(fill));

            let left = 26.0 - w / 2.0;
            let badge = pill.as_ref().map_or(0.0, |pill| pill_box(pen, pill, w, h));
            let ink = kit.medium(25.0, small).fit(title, w - 60.0 - badge);
            pen.centred(title, ink, left, 40.0 - h / 2.0, Align::Left);
            let ink = kit.bold(54.0, large).fit(value, w - 52.0);
            pen.centred(value, ink, left, 102.0 - h / 2.0, Align::Left);
        }

        Shape::Success { text, subtext } => {
            let good = color("good");
            pen.fill(plate(w, h, kit.theme.radius.panel), good);
            let left = -w / 2.0;
            pen.mark(left + 60.0, 0.0, 30.0, true, (WHITE, good));

            let lift = if subtext.is_some() { -18.0 } else { 0.0 };
            let ink = kit.bold(32.0, WHITE).fit(text, w - 134.0);
            pen.centred(text, ink, left + 110.0, lift, Align::Left);
            if let Some(subtext) = subtext {
                let ink = kit.medium(24.0, faded(WHITE, 0.9)).fit(subtext, w - 134.0);
                pen.centred(subtext, ink, left + 110.0, 24.0, Align::Left);
            }
        }

        _ => {}
    }
}

/// De 0 à 1 pendant que `then` remplace ce qu'il y avait.
fn changed(then: &Option<Then>, start: f32, t: f32) -> f32 {
    then.as_ref()
        .map_or(0.0, |then| ease((t - start - then.after) / 0.3))
}

/// Pastille en haut à droite d'un encart ; retourne la place qu'elle prend.
fn pill_box(pen: &mut Pen, pill: &Pill, w: f32, h: f32) -> f32 {
    let kit = pen.kit;
    let ink = kit.bold(22.0, WHITE).fit(&pill.text, w * 0.4);
    let width = ink.width(&pill.text) + 56.0;
    let (x, y) = (w / 2.0 - 22.0 - width, 28.0 - h / 2.0);

    let color = kit.color(pill.color.as_deref().unwrap_or("good"));
    pen.fill(rounded(x, y, width, 46.0, 23.0), color);
    pen.centred(&pill.text, ink, x + width / 2.0, y + 23.0, Align::Center);
    width
}

fn list_row(pen: &mut Pen, element: &Element, t: f32, w: f32, h: f32) {
    let Shape::ListRow {
        title,
        subtitle,
        amount,
        amount_color,
        initial,
        then,
    } = &element.shape
    else {
        return;
    };

    let kit = pen.kit;
    let ink_color = kit.color("ink");
    pen.fill(plate(w, h, 18.0), kit.color("panel"));

    let mut left = 24.0 - w / 2.0;
    if let Some(initial) = initial {
        let disc = element.color.as_deref().map(|color| kit.color(color));
        let letter = disc.map_or(ink_color, |_| WHITE);
        pen.fill(
            PathBuilder::from_circle(left + 28.0, 0.0, 30.0),
            disc.unwrap_or(faded(ink_color, 0.07)),
        );
        let initial = initial.to_string();
        let ink = kit.bold(30.0, letter).fit(&initial, 48.0);
        pen.centred(&initial, ink, left + 28.0, 0.0, Align::Center);
        left += 78.0;
    }

    // À droite : le montant, ou ce qu'il devient.
    let done = changed(then, element.start(), t);
    let right = w / 2.0 - 24.0;
    let mut taken = 0.0_f32;
    let mut write = |text: &str, color: &str, shown: f32| {
        let ink = kit
            .bold(28.0, faded(kit.color(color), shown))
            .fit(text, w * 0.45);
        taken = taken.max(ink.width(text) + 16.0);
        pen.centred(text, ink, right, 0.0, Align::Right);
    };
    if let Some(amount) = amount {
        let color = amount_color.as_deref().unwrap_or("ink");
        write(amount, color, (1.0 - done * 2.0).max(0.0));
    }
    if let Some(then) = then {
        let color = then.color.as_deref().unwrap_or("good");
        write(&then.text, color, (done * 2.0 - 1.0).max(0.0));
    }

    let room = right - taken - left;
    let lift = if subtitle.is_some() { -17.0 } else { 0.0 };
    let ink = kit.bold(29.0, ink_color).fit(title, room);
    pen.centred(title, ink, left, lift, Align::Left);
    if let Some(subtitle) = subtitle {
        let ink = kit.medium(22.0, kit.color("muted")).fit(subtitle, room);
        pen.centred(subtitle, ink, left, 21.0, Align::Left);
    }
}

/// Fond d'une carte bancaire, devant comme derrière. `own` : couleur qui remplace le dégradé
/// du thème.
fn card_body(pen: &mut Pen, own: Option<Rgba>, (w, h): (f32, f32), lifted: bool) {
    let kit = pen.kit;
    let [from, to] = match own {
        Some(color) => [blend(color, [0, 0, 0, 255], 0.45), color],
        None => kit.card_colors(),
    };

    let radius = kit.theme.radius.card_ratio * w;
    if !lifted {
        // L'ombre garde ses proportions sur une petite carte.
        let k = (w / 780.0).min(1.0);
        let shadow = Shadow {
            blur: CARD_SHADOW.blur * k,
            drop: CARD_SHADOW.drop * k,
            ..CARD_SHADOW
        };
        pen.shadow((w, h), radius, shadow);
    }

    // Point où 0,75·x + 0,25·y vaut 1, dans le sens du dégradé.
    let (gx, gy) = (0.75 / w, 0.25 / h);
    let norm = gx * gx + gy * gy;
    let origin = Point::from_xy(-w / 2.0, -h / 2.0);
    let end = Point::from_xy(origin.x + gx / norm, origin.y + gy / norm);
    pen.gradient(plate(w, h, radius), (origin, from), (end, to));
}

/// Face d'une pièce : un rebord, un creux, et le signe frappé au milieu.
fn coin(pen: &mut Pen, (text, logo): (&str, Option<&Photo>), size: f32, color: Rgba) {
    const BLACK: Rgba = [0, 0, 0, 255];
    let half = size / 2.0;
    let disc = |radius: f32| PathBuilder::from_circle(0.0, 0.0, radius);
    let (light, dark) = (blend(color, WHITE, 0.4), blend(color, BLACK, 0.3));
    let (top, bottom) = (Point::from_xy(-half, -half), Point::from_xy(half, half));

    pen.fill(disc(half), color);
    // Éclairé d'en haut à gauche : un creux est sombre de ce côté, clair de l'autre.
    pen.gradient(disc(half * 0.87), (top, dark), (bottom, light));
    pen.gradient(
        disc(half * 0.84),
        (top, blend(color, WHITE, 0.12)),
        (bottom, blend(color, BLACK, 0.1)),
    );

    if let Some(logo) = logo {
        pen.photo(logo, (size * 0.56, size * 0.56), 0.0, false);
        return;
    }

    let mut ink = pen.kit.bold(size * 0.5, color).fit(text, size * 0.6);
    let step = size * 0.008;
    for (away, color) in [
        (-step, blend(color, WHITE, 0.55)),
        (step, blend(color, BLACK, 0.5)),
        (0.0, blend(color, BLACK, 0.14)),
    ] {
        ink.color = color;
        pen.moved(away, away).text(text, ink, Align::Center, None);
    }
}

/// Dos d'une carte : piste magnétique, signature et cryptogramme.
fn card_back(pen: &mut Pen, shape: &Shape, w: f32, h: f32) {
    let Shape::CardBack {
        brand,
        cvv,
        label,
        logo,
        ..
    } = shape
    else {
        return;
    };

    let kit = pen.kit;
    let mut pen = pen.moved(-w / 2.0, -h / 2.0);
    pen.fill(rounded(0.0, 0.11 * h, w, 0.18 * h, 0.0), [12, 14, 22, 255]);

    let (top, tall) = (0.4 * h, 0.15 * h);
    let radius = 0.008 * w;
    pen.fill(
        rounded(0.07 * w, top, 0.86 * w, tall, radius),
        [236, 238, 246, 255],
    );
    for i in 0..4 {
        let y = top + tall * (0.2 + 0.2 * i as f32);
        let line = rounded(0.085 * w, y, 0.6 * w, 0.003 * w, 0.0);
        pen.fill(line, [200, 206, 224, 255]);
    }

    let code = match cvv {
        Some(Cvv::Number(number)) => Some(number.to_string()),
        Some(Cvv::Shown(true)) => Some("•••".to_owned()),
        Some(Cvv::Shown(false)) | None => None,
    };
    if let Some(code) = code {
        pen.fill(rounded(0.75 * w, top, 0.18 * w, tall, radius), WHITE);
        let ink = kit.bold(0.05 * w, kit.color("ink")).fit(&code, 0.15 * w);
        pen.centred(&code, ink, 0.84 * w, top + tall / 2.0, Align::Center);

        let ink = kit.medium(0.026 * w, PALE);
        pen.centred("CVV", ink, 0.93 * w, top - 0.045 * h, Align::Right);
    }

    let name = match brand {
        Some(brand) => brand.clone(),
        None => kit.theme.brand().to_uppercase(),
    };
    if let Some(photo) = logo.as_deref().and_then(|name| kit.files.picture(name)) {
        let (wide, tall) = logo_size(photo, (0.4 * w, 0.16 * h));
        pen.moved(0.93 * w - wide / 2.0, 0.84 * h)
            .photo(photo, (wide, tall), 0.0, false);
    } else {
        let ink = kit.bold(0.05 * w, WHITE).fit(&name, 0.4 * w);
        pen.centred(&name, ink, 0.93 * w, 0.84 * h, Align::Right);
    }
    if let Some(label) = label {
        let ink = kit.medium(0.03 * w, PALE).fit(label, 0.44 * w);
        pen.centred(label, ink, 0.07 * w, 0.84 * h, Align::Left);
    }
}

/// Plus grande taille d'un logo dans cette place, sans le déformer.
fn logo_size(photo: &Photo, room: (f32, f32)) -> (f32, f32) {
    let (w, h) = photo.size();
    let scale = (room.0 / w).min(room.1 / h);
    (w * scale, h * scale)
}

/// Largeur nécessaire aux textes de la carte de référence (780 unités).
pub(super) fn card_width(kit: &Kit, shape: &Shape) -> f32 {
    let Shape::Card {
        brand,
        label,
        currency,
        expiry,
        logo,
        ..
    } = shape
    else {
        return 780.;
    };
    let mut w: f32 = 0.;
    if let Some(text) = brand.as_ref().filter(|_| logo.is_none()) {
        w = w.max(kit.bold(53.04, WHITE).width(text) / 0.6);
    }
    if let Some(text) = label {
        w = w.max(kit.medium(24.96, WHITE).width(text) / 0.6);
    }
    if let Some(text) = currency {
        w = w.max(kit.bold(48.36, WHITE).width(text) / 0.22);
    }
    if let Some(text) = expiry {
        w = w.max(kit.medium(29.64, WHITE).width(text) / 0.3);
    }
    w
}

/// Face avant d'une carte bancaire de largeur `w`.
fn card(pen: &mut Pen, shape: &Shape, w: f32, h: f32) {
    let Shape::Card {
        size,
        brand,
        number_last4,
        expiry,
        currency,
        label,
        logo,
        ..
    } = shape
    else {
        return;
    };

    let kit = pen.kit;
    // Élargir le support sans agrandir en même temps les lettres.
    let base = if *size == CardSize::Auto {
        w.min(780.)
    } else {
        w
    };
    let chip = kit.theme.paint(&kit.theme.card.chip).unwrap_or(WHITE);
    let radius = kit.theme.radius.card_ratio * w;
    let disc = ellipse_in_plate(
        (0.375 * w, -0.525 * h),
        (0.375 * w, 0.575 * h),
        (w, h),
        radius,
    );
    pen.fill(disc, faded(WHITE, 0.055));

    let mut pen = pen.moved(-w / 2.0, -h / 2.0);
    let logo = logo.as_deref().and_then(|name| kit.files.picture(name));
    if let Some(photo) = logo {
        let (wide, tall) = logo_size(photo, (0.5 * w, 0.2 * h));
        pen.moved(0.07 * w + wide / 2.0, 0.17 * h)
            .photo(photo, (wide, tall), 0.0, false);
    }

    // Les hauteurs de la maquette sont celles du haut des lettres.
    let mut write = |text: &str, ink: Ink, x: f32, top: f32, align: Align| {
        pen.line(text, ink, x * w, top * h + 1.05 * ink.size, align);
    };

    let name = match brand {
        Some(brand) => brand.clone(),
        None => kit.theme.brand().to_uppercase(),
    };
    if logo.is_none() {
        let ink = kit.bold(0.068 * base, WHITE).fit(&name, 0.6 * w);
        write(&name, ink, 0.07, 0.1, Align::Left);
    }

    if let Some(currency) = currency {
        let ink = kit
            .bold(0.062 * base, kit.color("accent"))
            .fit(currency, 0.22 * w);
        write(currency, ink, 0.93, 0.1, Align::Right);
    }

    let last = number_last4
        .as_ref()
        .map_or_else(|| "1234".to_owned(), ToString::to_string);
    let number = format!("••••  ••••  ••••  {last}");
    let ink = kit.medium(0.055 * base, WHITE).fit(&number, 0.86 * w);
    write(&number, ink, 0.07, 0.62, Align::Left);

    if let Some(label) = label {
        let ink = kit.medium(0.032 * base, PALE).fit(label, 0.6 * w);
        write(label, ink, 0.07, 0.83, Align::Left);
    }
    let expiry = expiry.as_deref().unwrap_or("12/29");
    let ink = kit.medium(0.038 * base, WHITE).fit(expiry, 0.3 * w);
    write(expiry, ink, 0.93, 0.81, Align::Right);

    let radius = 10.0 * w / 780.0;
    pen.fill(
        rounded(0.07 * w, 0.37 * h, 0.12 * w, 0.16 * h, radius),
        chip,
    );
    for y in [0.41, 0.45, 0.49] {
        let line = rounded(0.07 * w, y * h, 0.12 * w, 2.0 * w / 780.0, 0.0);
        pen.fill(line, blend(chip, [0, 0, 0, 255], 0.3));
    }
}

/// Contour de l'écran d'un téléphone centré sur l'origine.
pub(super) fn screen_outline() -> Option<tiny_skia::Path> {
    plate(SCREEN.0, SCREEN.1, 64.0)
}

/// Encoche, dessinée par-dessus les écrans.
pub(super) fn notch(pen: &mut Pen) {
    let top = 30.0 - BODY.1 / 2.0;
    pen.fill(rounded(-70.0, top, 140.0, 32.0, 16.0), [14, 16, 22, 255]);
}

/// Titre et marque en haut d'un écran, depuis son coin haut gauche. Retourne la hauteur
/// où commence le contenu.
pub(super) fn header(pen: &mut Pen, title: Option<&str>, brand: &str) -> f32 {
    let kit = pen.kit;
    let ink = kit.bold(24.0, kit.color("muted")).fit(brand, 180.0);
    let taken = ink.width(brand);
    pen.line(brand, ink, SCREEN.0 - 36.0, 105.0 + 25.0, Align::Right);

    if let Some(title) = title {
        let ink = kit
            .bold(40.0, kit.color("ink"))
            .fit(title, SCREEN.0 - 96.0 - taken);
        pen.line(title, ink, 36.0, 95.0 + 42.0, Align::Left);
    }

    if title.is_some() || !brand.is_empty() {
        170.0
    } else {
        100.0
    }
}
