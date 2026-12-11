//! Transcription locale par whisper.cpp.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
};

use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
};

use tokio_util::sync::CancellationToken;

use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Paroles d'un média, en temps du média.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transcript {
    pub language: String,
    pub words: Vec<Word>,
}

#[derive(Debug, Clone)]
pub struct Whisper {
    program: PathBuf,
    model: PathBuf,
}

impl Whisper {
    /// Cherche `whisper/whisper-cli` et son modèle dans `dirs`.
    pub fn discover(dirs: &[PathBuf]) -> Result<Self> {
        dirs.iter()
            .map(|dir| {
                let dir = dir.join("whisper");
                Self {
                    program: dir.join(format!("whisper-cli{}", std::env::consts::EXE_SUFFIX)),
                    model: dir.join("model.bin"),
                }
            })
            .find(|w| w.program.is_file() && w.model.is_file())
            .ok_or_else(|| {
                Error::invalid(
                    "la transcription n'est pas installée (lancez scripts/fetch-whisper.ps1)",
                )
            })
    }

    /// Transcrit `audio.wav` (16 kHz mono) du dossier `work`.
    ///
    /// Les chemins sont relatifs à `work` : whisper lit mal les accents sous Windows.
    pub async fn run(
        &self,
        work: &Path,
        language: &str,
        cancel: &CancellationToken,
        mut on_progress: impl FnMut(f64),
    ) -> Result<Transcript> {
        let threads = std::thread::available_parallelism()
            .map_or(4, |n| n.get() / 2)
            .clamp(1, 8);

        let mut command = Command::new(&self.program);
        command
            .current_dir(work)
            .arg("-m")
            .arg(&self.model)
            // Un segment par mot.
            .args(["-f", "audio.wav", "-ml", "1", "-sow"])
            .args(["-l", language, "-t", &threads.to_string()])
            // Calage précis des mots (DTW), incompatible avec « flash attention ». Le nom
            // est celui du modèle téléchargé par scripts/fetch-whisper.ps1.
            .args(["-dtw", "small", "-nfa"])
            .args(["-ojf", "-of", "out", "-pp"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = command.spawn()?;
        let Some(stderr) = child.stderr.take() else {
            return Err(Error::Whisper("sortie du processus indisponible".into()));
        };

        let mut lines = BufReader::new(stderr).split(b'\n');
        let mut last = String::new();

        loop {
            tokio::select! {
                () = cancel.cancelled() => {
                    child.kill().await?;
                    return Err(Error::Cancelled);
                }

                line = lines.next_segment() => match line? {
                    Some(line) => {
                        let line = String::from_utf8_lossy(&line).trim().to_owned();
                        if let Some(progress) = parse_progress(&line) {
                            on_progress(progress);
                        } else if !line.is_empty() {
                            last = line;
                        }
                    }

                    None => break,
                },
            }
        }

        if !child.wait().await?.success() {
            return Err(Error::Whisper(last));
        }

        let json = tokio::fs::read(work.join("out.json"))
            .await
            .map_err(|_| Error::Whisper(format!("aucun résultat. {last}")))?;

        parse_output(&json)
    }
}

/// `auto` ou un code de langue (`fr`, `en`…).
pub fn check_language(language: Option<&str>) -> Result<String> {
    let language = language.map_or("auto", str::trim).to_ascii_lowercase();
    let valid = matches!(language.len(), 2..=4) && language.bytes().all(|b| b.is_ascii_lowercase());

    if valid {
        Ok(language)
    } else {
        Err(Error::invalid(
            "langue invalide (attendu : un code comme fr ou en)",
        ))
    }
}

fn parse_progress(line: &str) -> Option<f64> {
    let (_, value) = line.split_once("progress =")?;
    let percent: f64 = value.trim().trim_end_matches('%').trim().parse().ok()?;

    Some((percent / 100.0).clamp(0.0, 1.0))
}

#[derive(Deserialize)]
struct Output {
    result: Option<OutputResult>,
    transcription: Vec<Segment>,
}

#[derive(Deserialize)]
struct OutputResult {
    language: Option<String>,
}

#[derive(Deserialize)]
struct Segment {
    offsets: Offsets,
    text: String,
    #[serde(default)]
    tokens: Vec<Token>,
}

#[derive(Deserialize)]
struct Token {
    text: String,

    /// Centièmes de seconde, négatif si inconnu.
    #[serde(default = "unknown")]
    t_dtw: i64,
}

fn unknown() -> i64 {
    -1
}

/// Le calage DTW retarde d'autant sur le début réel du mot.
const DTW_DELAY: f64 = 0.17;

impl Segment {
    /// Début et fin du mot. Sans DTW, whisper ignore les silences : il peut annoncer un
    /// début de phrase une seconde trop tôt.
    fn span(&self) -> (f64, f64) {
        let token = self
            .tokens
            .iter()
            .find(|t| t.t_dtw >= 0 && !t.text.starts_with('['));

        match token {
            Some(token) => {
                let start = (token.t_dtw as f64 / 100.0 - DTW_DELAY).max(0.0);
                let letters = self.text.trim().chars().count() as f64;
                // Une durée surestimée ferait déborder le mot d'un clip coupé juste après.
                (start, start + 0.1 + 0.05 * letters)
            }

            None => {
                let start = self.offsets.from as f64 / 1000.0;
                (start, (self.offsets.to as f64 / 1000.0).max(start + 0.05))
            }
        }
    }
}

/// Millisecondes.
#[derive(Deserialize)]
struct Offsets {
    from: i64,
    to: i64,
}

fn parse_output(json: &[u8]) -> Result<Transcript> {
    // whisper peut couper un caractère accentué en deux : JSON pas toujours en UTF-8.
    let output: Output = serde_json::from_str(&String::from_utf8_lossy(json))
        .map_err(|error| Error::Whisper(format!("résultat illisible : {error}")))?;

    let mut words: Vec<Word> = Vec::new();
    for segment in output.transcription {
        let text = segment.text.trim();
        // « [Musique] », « (rires) » : ce ne sont pas des paroles.
        if text.is_empty() || text.starts_with(['[', '(', '*']) || text.ends_with([']', ')']) {
            continue;
        }

        let (start, end) = segment.span();
        if !text.chars().any(char::is_alphanumeric) {
            // Ponctuation seule : elle appartient au mot précédent.
            if let Some(last) = words.last_mut() {
                if text.starts_with(['?', '!', ':', ';', '»']) {
                    last.text.push('\u{a0}');
                }

                last.text.push_str(text);
            }

            continue;
        }

        words.push(Word {
            start,
            end,
            text: text.to_owned(),
        });
    }

    // Deux mots ne se chevauchent pas.
    for i in 1..words.len() {
        let next = words[i].start;
        let previous = &mut words[i - 1];

        if previous.end > next {
            previous.end = next.max(previous.start);
        }
    }

    Ok(Transcript {
        language: output
            .result
            .and_then(|r| r.language)
            .unwrap_or_else(|| "auto".into()),
        words,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_words_and_attaches_punctuation() {
        let json = r#"{"result":{"language":"fr"},"transcription":[
            {"offsets":{"from":0,"to":0},"text":""},
            {"offsets":{"from":120,"to":480},"text":" L'été"},
            {"offsets":{"from":480,"to":900},"text":" arrive"},
            {"offsets":{"from":900,"to":950},"text":" !"},
            {"offsets":{"from":1000,"to":3000},"text":" [Musique]"},
            {"offsets":{"from":3000,"to":3600},"text":" Oui,"},
            {"offsets":{"from":3400,"to":3400},"text":" non"}]}"#;
        let transcript = parse_output(json.as_bytes()).unwrap();
        assert_eq!(transcript.language, "fr");
        let words: Vec<(&str, f64, f64)> = transcript
            .words
            .iter()
            .map(|w| (w.text.as_str(), w.start, w.end))
            .collect();

        assert_eq!(
            words,
            [
                ("L'été", 0.12, 0.48),
                ("arrive\u{a0}!", 0.48, 0.9),
                ("Oui,", 3.0, 3.4),
                ("non", 3.4, 3.4 + 0.05),
            ]
        );
    }

    #[test]
    fn prefers_precise_word_times() {
        let json = r#"{"transcription":[
            {"offsets":{"from":2800,"to":3000},"text":" ans.","tokens":[
                {"text":"[_BEG_]","t_dtw":-1},{"text":" ans","t_dtw":286}]},
            {"offsets":{"from":3000,"to":3280},"text":" Vos","tokens":[
                {"text":" Vos","t_dtw":402}]},
            {"offsets":{"from":3280,"to":3830},"text":" échanges","tokens":[
                {"text":" échanges","t_dtw":420}]},
            {"offsets":{"from":5000,"to":5400},"text":" fin","tokens":[{"text":" fin"}]}]}"#;
        let words = parse_output(json.as_bytes()).unwrap().words;
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} au lieu de {b}");
        near(words[0].start, 2.69);
        // Le mot s'arrête avant le silence…
        near(words[0].end, 2.69 + 0.1 + 0.2);
        near(words[1].start, 3.85);
        // … ou au mot suivant.
        near(words[1].end, 4.03);
        near(words[3].start, 5.0);
    }

    #[test]
    fn tolerates_broken_utf8_but_not_broken_json() {
        let mut json = br#"{"transcription":[{"offsets":{"from":0,"to":100},"text":" a"#.to_vec();
        json.push(0xC3);
        json.extend(br#""}]}"#);
        assert_eq!(parse_output(&json).unwrap().words.len(), 1);
        assert!(parse_output(b"{oops").is_err());
    }

    #[test]
    fn progress_and_language() {
        let line = "whisper_print_progress_callback: progress =  45%";
        assert_eq!(parse_progress(line), Some(0.45));
        assert_eq!(parse_progress("whisper_init"), None);
        assert_eq!(check_language(None).unwrap(), "auto");
        assert_eq!(check_language(Some("FR")).unwrap(), "fr");

        for bad in ["", "-x", "français", "../a"] {
            assert!(check_language(Some(bad)).is_err(), "{bad}");
        }
    }
}
