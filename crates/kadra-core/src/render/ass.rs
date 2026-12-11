//! Textes animés : un fichier de sous-titres ASS, dessiné par libass.

use crate::{
    fonts,
    model::{Animation, Clip, Property, TextStyle, TextWord},
};

/// Déplacement d'un texte qui glisse, en fraction de la hauteur.
const SLIDE: f64 = 0.03;

/// Couleur de l'ombre, à demi transparente.
const SHADOW: &str = "&H60000000";

/// Texte, calé sur les images.
pub struct Cue<'a> {
    pub clip: &'a Clip,
    pub style: &'a TextStyle,
    pub start: f64,
    pub end: f64,
    pub fps: u32,
}

/// Contenu du fichier ASS.
pub fn script((width, height): (u32, u32), cues: &[Cue]) -> String {
    let mut out = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {width}\nPlayResY: {height}\n\
         WrapStyle: 2\nScaledBorderAndShadow: yes\nYCbCr Matrix: None\n\n[V4+ Styles]\n\
         Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, \
         BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, \
         BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n"
    );

    for (index, cue) in cues.iter().enumerate() {
        let style = cue.style;
        // Bordure 4 : fond plein, dont l'ombre donne la marge.
        let (border, shadow, back) = match &style.background {
            Some(color) => (4, style.size * 0.3, full_color(color)),
            None => (1, style.shadow, SHADOW.into()),
        };

        // Les polices livrées n'ont qu'une graisse : les engraisser les déformerait.
        let bold = if style.font == fonts::DEFAULT { -1 } else { 0 };

        out += &format!(
            "Style: S{index},{font},{size:.1},{color},{color},{outline_color},{back},\
             {bold},0,0,0,100,100,0,0,{border},{outline:.1},{shadow:.1},5,0,0,0,1\n",
            font = style.font,
            size = style.size * fonts::line_height(&style.font),
            color = full_color(&style.color),
            outline_color = full_color(&style.outline_color),
            outline = style.outline,
        );
    }

    out += "\n[Events]\n\
            Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";
    for (index, cue) in cues.iter().enumerate() {
        for line in lines(cue, f64::from(width), f64::from(height)) {
            out += &format!(
                "Dialogue: 0,{},{},S{index},,0,0,0,,{{{}}}{}\n",
                timestamp(line.start),
                timestamp(line.end),
                line.tags,
                line.text
            );
        }
    }

    out
}

struct Line {
    start: f64,
    end: f64,
    tags: String,
    text: String,
}

/// Place d'un texte à un instant du clip.
struct Pose {
    x: f64,
    y: f64,
    scale: f64,
    rotation: f64,
    opacity: f64,
}

impl Pose {
    fn at(cue: &Cue, local: f64, width: f64, height: f64) -> Self {
        let value = |property| cue.clip.value(property, local);

        Self {
            x: (cue.style.x + value(Property::X)) * width,
            y: (cue.style.y + value(Property::Y)) * height,
            scale: value(Property::Scale),
            rotation: value(Property::Rotation),
            opacity: value(Property::Opacity),
        }
    }

    /// Balises de taille, de rotation et d'opacité.
    fn tags(&self, style: &TextStyle) -> String {
        let mut tags = String::new();

        if self.scale != 1.0 {
            let percent = self.scale * 100.0;
            tags += &format!("\\fscx{percent:.1}\\fscy{percent:.1}");
        }

        if self.rotation != 0.0 {
            // ASS tourne dans le sens inverse des aiguilles d'une montre.
            tags += &format!("\\frz{:.2}", -self.rotation);
        }

        if self.opacity < 1.0 {
            let faded = |color: &str| {
                let transparency = u8::from_str_radix(&color[2..4], 16).unwrap_or(0);
                let opaque = f64::from(255 - transparency) * self.opacity;
                format!("&H{:02X}&", 255 - opaque.round() as u8)
            };

            let back = match &style.background {
                Some(color) => full_color(color),
                None => SHADOW.to_owned(),
            };

            tags += &format!(
                "\\1a{}\\3a{}\\4a{}",
                faded(&full_color(&style.color)),
                faded(&full_color(&style.outline_color)),
                faded(&back)
            );
        }

        tags
    }
}

/// Grossissement d'un texte qui rebondit, `local` secondes après son apparition.
fn pop_scale(local: f64) -> f64 {
    match local.max(0.0) {
        t if t < 0.12 => 0.7 + 0.36 * t / 0.12,
        t if t < 0.2 => 1.06 - 0.06 * (t - 0.12) / 0.08,
        _ => 1.0,
    }
}

/// Un texte qui bouge : une ligne par image, car ASS ne sait pas suivre des images clés.
fn moving_lines(cue: &Cue, width: f64, height: f64) -> Vec<Line> {
    let style = cue.style;
    let words = style.words();
    let duration = cue.end - cue.start;
    let starts = style.word_starts(duration);
    let step = 1.0 / f64::from(cue.fps);
    let count = (duration / step).round() as u64;

    (0..count)
        .map(|index| {
            let local = index as f64 * step;
            let current = starts.iter().rposition(|s| *s <= local).unwrap_or(0);
            let mut pose = Pose::at(cue, local, width, height);
            let mut fade_in = cue.clip.fade_in;

            match style.animation {
                Animation::Pop => pose.scale *= pop_scale(local),
                Animation::Word => {
                    let since = starts.get(current).copied().unwrap_or(0.0);
                    pose.scale *= pop_scale(local - if current == 0 { 0.0 } else { since });
                }

                Animation::Slide => {
                    pose.y += height * SLIDE * (1.0 - local / 0.22).max(0.0);
                    fade_in = fade_in.max(0.15);
                }

                _ => {}
            }

            let rise = if fade_in > 0.0 { local / fade_in } else { 1.0 };
            let left = duration - local;
            let fall = match cue.clip.fade_out {
                fade if fade > 0.0 => left / fade,
                _ => 1.0,
            };

            pose.opacity *= rise.min(fall).clamp(0.0, 1.0);

            Line {
                start: cue.start + local,
                end: cue.start + local + step,
                tags: format!("\\pos({:.1},{:.1}){}", pose.x, pose.y, pose.tags(style)),
                text: spoken(style, &words, current),
            }
        })
        .collect()
}

fn lines(cue: &Cue, width: f64, height: f64) -> Vec<Line> {
    if cue.clip.is_moving() {
        return moving_lines(cue, width, height);
    }

    let style = cue.style;
    let pose = Pose::at(cue, 0.0, width, height);
    let (x, y) = (pose.x, pose.y);
    let shape = pose.tags(style);
    let pop = pop_tags(pose.scale);
    let at = format!("\\pos({x:.1},{y:.1}){shape}");
    let (fade_in, fade_out) = (millis(cue.clip.fade_in), millis(cue.clip.fade_out));
    let words = style.words();

    let one = |tags: String| {
        vec![Line {
            start: cue.start,
            end: cue.end,
            tags,
            text: words
                .iter()
                .map(|w| w.separator() + &paint(style, w, false))
                .collect(),
        }]
    };

    match style.animation {
        Animation::None => one(format!("{at}\\fad({fade_in},{fade_out})")),
        Animation::Pop => one(format!("{at}\\fad({fade_in},{fade_out}){pop}")),
        Animation::Slide => {
            let from = y + height * SLIDE;
            let fade_in = fade_in.max(150);

            one(format!(
                "\\move({x:.1},{from:.1},{x:.1},{y:.1},0,220){shape}\\fad({fade_in},{fade_out})"
            ))
        }

        Animation::Highlight | Animation::Word | Animation::Reveal => {
            let mut starts = style.word_starts(cue.end - cue.start);
            // Rien ne doit manquer avant le premier mot.
            if let Some(first) = starts.first_mut() {
                *first = 0.0;
            }

            let last = words.len().saturating_sub(1);
            (0..words.len())
                .map(|current| {
                    let end = match starts.get(current + 1) {
                        Some(next) => (cue.start + next).min(cue.end),
                        None => cue.end,
                    };

                    let fade = format!(
                        "\\fad({},{})",
                        if current == 0 { fade_in } else { 0 },
                        if current == last { fade_out } else { 0 }
                    );

                    let pop = match style.animation {
                        Animation::Word => pop.as_str(),
                        _ => "",
                    };

                    Line {
                        start: (cue.start + starts[current]).min(end),
                        end,
                        tags: format!("{at}{fade}{pop}"),
                        text: spoken(style, &words, current),
                    }
                })
                .filter(|line| line.end > line.start)
                .collect()
        }
    }
}

/// Rebond d'un texte grossi `scale` fois.
fn pop_tags(scale: f64) -> String {
    let [from, over, to] = [70.0, 106.0, 100.0].map(|percent| {
        let size = format!("{:.1}", percent * scale);
        let size = size.trim_end_matches(".0");
        format!("\\fscx{size}\\fscy{size}")
    });

    format!("{from}\\t(0,120,{over})\\t(120,200,{to})")
}

/// Texte pendant que le mot `current` est dit.
fn spoken(style: &TextStyle, words: &[TextWord], current: usize) -> String {
    if style.animation == Animation::Word {
        return paint(style, &words[current], false);
    }

    words
        .iter()
        .enumerate()
        .map(|(i, word)| {
            let lit = style.animation == Animation::Highlight && i == current;
            let text = paint(style, word, lit);
            let text = match style.animation {
                // Les mots à venir gardent leur place ; le fond, lui, reste visible.
                Animation::Reveal if i == current + 1 => {
                    format!("{{\\1a&HFF&\\3a&HFF&}}{text}")
                }

                _ => text,
            };

            word.separator() + &text
        })
        .collect()
}

/// Un mot, en couleur s'il est prononcé ou marqué.
fn paint(style: &TextStyle, word: &TextWord, lit: bool) -> String {
    let text = escape(&word.text);
    if !lit && !word.marked {
        return text;
    }

    format!(
        "{{\\1c{}}}{text}{{\\1c{}}}",
        inline_color(&style.highlight_color),
        inline_color(&style.color)
    )
}

/// Neutralise les balises : le texte de l'utilisateur ne doit rien commander.
fn escape(text: &str) -> String {
    // Un caractère invisible sépare la barre de ce qui la suit.
    text.replace('\\', "\\\u{2060}")
        .replace('{', "\\{")
        .replace('}', "\\}")
        .replace(['\r', '\n'], " ")
}

/// `#RRGGBB[AA]` → `&HAABBGGRR`, où `AA` est la transparence.
fn full_color(hex: &str) -> String {
    let part = |from: usize| hex.get(from..from + 2).unwrap_or("00");
    let opacity = match hex.len() {
        9 => u8::from_str_radix(part(7), 16).unwrap_or(255),
        _ => 255,
    };

    format!("&H{:02X}{}{}{}", 255 - opacity, part(5), part(3), part(1)).to_uppercase()
}

fn inline_color(hex: &str) -> String {
    format!("&H{}&", &full_color(hex)[4..])
}

fn millis(seconds: f64) -> u64 {
    (seconds.max(0.0) * 1000.0).round() as u64
}

/// Arrondi vers le bas : une image affichée à cet instant précis est incluse au début
/// et exclue à la fin.
fn timestamp(seconds: f64) -> String {
    let hundredths = (seconds.max(0.0) * 100.0 + 1e-6).floor() as u64;
    let (total, hundredths) = (hundredths / 100, hundredths % 100);

    format!(
        "{}:{:02}:{:02}.{hundredths:02}",
        total / 3600,
        total / 60 % 60,
        total % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::text_clip;

    fn render(content: &str, animation: Animation) -> String {
        let mut clip = text_clip(content, 1.0, 2.0);
        clip.fade_in = 0.1;

        if let Some(style) = clip.text.as_mut() {
            style.animation = animation;
            style.background = Some("#11223380".into());
        }

        let cue = Cue {
            style: clip.text.as_ref().unwrap(),
            clip: &clip,
            start: 1.0,
            end: 3.0,
            fps: 30,
        };

        script((1080, 1920), &[cue])
    }

    #[test]
    fn moving_text_gets_one_line_per_frame() {
        let mut clip = text_clip("Bonjour", 2.0, 1.0);
        let key = |time, value| crate::model::Keyframe {
            property: Property::Rotation,
            time,
            value,
            easing: crate::model::Easing::Linear,
        };

        clip.set_keys(Property::Rotation, vec![key(0.0, 0.0), key(1.0, 90.0)]);
        clip.transform.opacity = 0.5;

        let cue = Cue {
            style: clip.text.as_ref().unwrap(),
            clip: &clip,
            start: 2.0,
            end: 3.0,
            fps: 30,
        };

        let out = script((1080, 1920), &[cue]);
        let lines: Vec<&str> = out.lines().filter(|l| l.starts_with("Dialogue")).collect();
        assert_eq!(lines.len(), 30);
        assert!(lines[0].contains(",0:00:02.00,0:00:02.03,"), "{}", lines[0]);
        assert!(lines[15].contains("\\frz-45.00\\1a&H7F&"), "{}", lines[15]);
    }

    #[test]
    fn highlighted_words() {
        insta::assert_snapshot!(render("Un deux\ntrois", Animation::Highlight));
    }

    #[test]
    fn other_animations() {
        let events = |animation| -> Vec<String> {
            render("Un deux", animation)
                .lines()
                .filter(|l| l.starts_with("Dialogue"))
                .map(str::to_owned)
                .collect()
        };

        assert_eq!(events(Animation::Word).len(), 2);
        assert!(events(Animation::Word)[1].ends_with("}deux"));
        assert!(events(Animation::Reveal)[0].ends_with("Un {\\1a&HFF&\\3a&HFF&}deux"));
        assert!(events(Animation::Pop)[0].contains("\\t(0,120"));
        assert!(events(Animation::Slide)[0].contains("\\move("));
    }

    #[test]
    fn marked_words_fonts_and_shadow() {
        let mut clip = text_clip("un *secret*", 0.0, 1.0);
        let style = clip.text.as_mut().unwrap();
        style.font = "Bebas Neue".into();
        style.shadow = 5.0;

        let cue = Cue {
            style: clip.text.as_ref().unwrap(),
            clip: &clip,
            start: 0.0,
            end: 1.0,
            fps: 30,
        };

        let out = script((1080, 1920), &[cue]);
        assert!(out.contains("Style: S0,Bebas Neue,109.2,"), "{out}");
        assert!(out.contains("&H60000000,0,0,0,0,100,100,0,0,1,6.0,5.0,5,"));
        assert!(out.ends_with("}un {\\1c&H00D4FF&}secret{\\1c&HFFFFFF&}\n"));
    }

    #[test]
    fn user_text_cannot_inject_anything() {
        let evil = "{\\p1}x\nDialogue: 0,0:00:00.00,9:00:00.00,S0,,0,0,0,,y";
        let out = render(evil, Animation::Pop);
        let lines = out.lines().filter(|l| l.starts_with("Dialogue"));
        assert_eq!(lines.count(), 1, "{out}");
        assert!(!out.contains("{\\p1}"), "{out}");
    }

    #[test]
    fn colors_and_times() {
        assert_eq!(full_color("#FF8000"), "&H000080FF");
        assert_eq!(full_color("#11223300"), "&HFF332211");
        assert_eq!(inline_color("#FF8000"), "&H0080FF&");
        assert_eq!(timestamp(3661.999), "1:01:01.99");
        assert_eq!(timestamp(1.0 / 30.0), "0:00:00.03");
    }
}
