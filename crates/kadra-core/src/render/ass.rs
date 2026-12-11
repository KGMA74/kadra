//! Textes animés : un fichier de sous-titres ASS, dessiné par libass.

use crate::{
    fonts,
    model::{Animation, Clip, TextStyle, TextWord},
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

fn lines(cue: &Cue, width: f64, height: f64) -> Vec<Line> {
    let style = cue.style;
    let (x, y) = (style.x * width, style.y * height);
    let at = format!("\\pos({x:.1},{y:.1})");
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
        Animation::Pop => one(format!("{at}\\fad({fade_in},{fade_out}){POP}")),
        Animation::Slide => {
            let from = y + height * SLIDE;
            let fade_in = fade_in.max(150);

            one(format!(
                "\\move({x:.1},{from:.1},{x:.1},{y:.1},0,220)\\fad({fade_in},{fade_out})"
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

                    let pop = if style.animation == Animation::Word {
                        POP
                    } else {
                        ""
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

const POP: &str = "\\fscx70\\fscy70\\t(0,120,\\fscx106\\fscy106)\\t(120,200,\\fscx100\\fscy100)";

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
        };

        script((1080, 1920), &[cue])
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
