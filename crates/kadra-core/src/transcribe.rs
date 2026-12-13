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

use crate::{align, Error, Result};

mod passages;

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

/// Ce qu'on sait déjà des paroles, pour aider la transcription.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Hints {
    /// `None` : détectée.
    pub language: Option<String>,

    /// Noms propres et marques, bien écrits.
    pub vocabulary: Vec<String>,

    /// Texte lu par la personne : il remplace ce que whisper a cru entendre.
    pub script: Option<String>,
}

/// Passages confiés à un même processus : une ligne de commande a une longueur limitée.
const BATCH: usize = 100;

const MAX_VOCABULARY: usize = 100;
const MAX_SCRIPT: usize = 30_000;

impl Hints {
    /// Vérifie et nettoie ce qui a été fourni.
    pub fn checked(self) -> Result<Self> {
        let vocabulary: Vec<String> = self
            .vocabulary
            .iter()
            .map(|term| term.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|term| !term.is_empty())
            .collect();

        if vocabulary.len() > MAX_VOCABULARY || vocabulary.iter().any(|t| t.chars().count() > 60) {
            return Err(Error::invalid(format!(
                "le vocabulaire contient {MAX_VOCABULARY} termes au plus, de 60 caractères chacun"
            )));
        }

        let script = self.script.filter(|script| !script.trim().is_empty());
        if script.as_ref().is_some_and(|s| s.len() > MAX_SCRIPT) {
            return Err(Error::invalid("le script est trop long"));
        }

        Ok(Self {
            language: Some(check_language(self.language.as_deref())?),
            vocabulary,
            script,
        })
    }

    /// Phrase soufflée à whisper avant chaque passage.
    fn prompt(&self) -> Option<String> {
        (!self.vocabulary.is_empty()).then(|| format!("{}.", self.vocabulary.join(", ")))
    }

    /// Les mots du script aux instants entendus, s'il y en a un.
    pub fn correct(&self, transcript: Transcript) -> Result<Transcript> {
        let Some(script) = &self.script else {
            return Ok(transcript);
        };

        let text = align::split_words(script);
        let aligned = align::align(&transcript.words, &text);

        if aligned.matched * 2 < text.len() {
            return Err(Error::invalid(format!(
                "le script ne correspond pas à ce qui est dit : {} mots retrouvés sur {}",
                aligned.matched,
                text.len()
            )));
        }

        Ok(Transcript {
            words: aligned.words,
            ..transcript
        })
    }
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
                    "la transcription n'est pas installée (lancez scripts/fetch-whisper)",
                )
            })
    }

    /// Transcrit `audio.wav` (16 kHz mono) du dossier `work`.
    ///
    /// Les chemins sont relatifs à `work` : whisper lit mal les accents sous Windows.
    pub async fn run(
        &self,
        work: &Path,
        hints: &Hints,
        cancel: &CancellationToken,
        mut on_progress: impl FnMut(f64),
    ) -> Result<Transcript> {
        let audio = tokio::fs::read(work.join("audio.wav")).await?;
        let passages = passages::split(&audio)?;
        drop(audio);

        for (index, passage) in passages.iter().enumerate() {
            let wav = passages::wav(&passage.samples);
            tokio::fs::write(work.join(format!("{index}.wav")), wav).await?;
        }

        let mut parts = Vec::with_capacity(passages.len());
        for from in (0..passages.len()).step_by(BATCH) {
            let range = from..passages.len().min(from + BATCH);
            let progress = |done: f64| on_progress((from as f64 + done) / passages.len() as f64);
            self.run_batch(work, range.clone(), hints, cancel, progress)
                .await?;

            for index in range {
                let json = tokio::fs::read(work.join(format!("{index}.json")))
                    .await
                    .map_err(|_| Error::Whisper("aucun résultat".into()))?;
                parts.push((passages[index].start, parse_output(&json)?));
            }
        }

        Ok(join(parts))
    }

    /// Transcrit `0.wav`, `1.wav`… vers `0.json`, `1.json`… L'avancement compte les
    /// passages finis.
    async fn run_batch(
        &self,
        work: &Path,
        passages: std::ops::Range<usize>,
        hints: &Hints,
        cancel: &CancellationToken,
        mut on_progress: impl FnMut(f64),
    ) -> Result<()> {
        let threads = std::thread::available_parallelism()
            .map_or(4, |n| n.get() / 2)
            .clamp(1, 8);

        let language = hints.language.as_deref().unwrap_or("auto");
        let mut command = Command::new(&self.program);
        command
            .current_dir(work)
            .arg("-m")
            .arg(&self.model)
            // Un segment par mot.
            .args(["-ml", "1", "-sow"])
            .args(["-l", language, "-t", &threads.to_string()])
            // Calage précis des mots (DTW), incompatible avec « flash attention ». Le nom
            // est celui du modèle téléchargé par scripts/fetch-whisper.ps1.
            .args(["-dtw", "small", "-nfa"])
            .args(["-ojf", "-pp"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        if let Some(prompt) = hints.prompt() {
            command.args(["--prompt", &prompt, "--carry-initial-prompt"]);
        }

        for index in passages {
            command.args(["-f", &format!("{index}.wav"), "-of", &index.to_string()]);
        }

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
        let (mut finished, mut current) = (0.0, 0.0);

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
                            // whisper repart de zéro à chaque passage.
                            if progress < current {
                                finished += 1.0;
                            }
                            current = progress;
                            on_progress(finished + current);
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

        Ok(())
    }
}

/// Remet les passages bout à bout, chacun à partir de son instant.
fn join(parts: Vec<(f64, Transcript)>) -> Transcript {
    let language = parts
        .iter()
        .find(|(_, part)| !part.words.is_empty())
        .map_or_else(|| "auto".into(), |(_, part)| part.language.clone());

    let mut words: Vec<Word> = Vec::new();
    for (start, part) in parts {
        for word in part.words {
            words.push(Word {
                start: word.start + start,
                end: word.end + start,
                text: word.text,
            });
        }
    }

    separate(&mut words);
    Transcript { language, words }
}

/// Deux mots ne se chevauchent pas.
fn separate(words: &mut [Word]) {
    for i in 1..words.len() {
        let next = words[i].start;
        let previous = &mut words[i - 1];

        if previous.end > next {
            previous.end = next.max(previous.start);
        }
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
                align::attach(&mut last.text, text);
            }

            continue;
        }

        words.push(Word {
            start,
            end,
            text: text.to_owned(),
        });
    }

    separate(&mut words);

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
    fn passages_are_put_end_to_end() {
        let part = |language: &str, words: &[(f64, f64, &str)]| Transcript {
            language: language.into(),
            words: words
                .iter()
                .map(|(start, end, text)| Word {
                    start: *start,
                    end: *end,
                    text: (*text).into(),
                })
                .collect(),
        };

        let joined = join(vec![
            (0.0, part("en", &[])),
            (10.0, part("fr", &[(1.0, 1.5, "un"), (9.8, 10.4, "deux")])),
            (20.0, part("fr", &[(0.1, 0.5, "trois")])),
        ]);
        assert_eq!(joined.language, "fr");
        assert_eq!(joined.words[0].start, 11.0);
        assert_eq!((joined.words[1].end, joined.words[2].start), (20.1, 20.1));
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
