//! Critères d'acceptation sur de vrais projets : `review_edit`, puis un export mesuré
//! (volume intégré et pic vrai). `KADRA_ACCEPT` : dossier qui contient des copies de projets.
//! `KADRA_ACCEPT_FINISH=1` : ajoute la finition et ses whooshs avant d'exporter.
//! `KADRA_ACCEPT_SETTINGS` : dossier où lire `caption-styles.json` et `scene-themes.json`,
//! sans quoi les scènes faites avec un thème enregistré ne sont pas relues.
//! `KADRA_ACCEPT_REVIEW_ONLY=1` : la vérification seule, sans export.
//!
//! cargo test -p kadra-core --test acceptance -- --ignored --nocapture

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use kadra_core::{
    command::Origin,
    engine::Engine,
    ffmpeg::Ffmpeg,
    jobs::JobStatus,
    model::Finish,
    render::{ExportOptions, Preset, Quality},
};

fn binaries() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/binaries")
}

/// Volume intégré et pic vrai d'un fichier, mesurés par `loudnorm`.
fn loudness(file: &Path) -> Option<(f64, f64)> {
    let ffmpeg = binaries().join("ffmpeg-x86_64-pc-windows-msvc.exe");
    let out = std::process::Command::new(ffmpeg)
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(file)
        .args(["-af", "loudnorm=print_format=json", "-f", "null", "-"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stderr);
    let json = &text[text.rfind('{')?..=text.rfind('}')?];
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let number = |key: &str| value[key].as_str()?.parse::<f64>().ok();
    Some((number("input_i")?, number("input_tp")?))
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "à la main, sur des copies de projets"]
async fn real_projects_meet_the_acceptance_criteria() {
    let Ok(root) = std::env::var("KADRA_ACCEPT") else {
        return;
    };
    let finish = std::env::var("KADRA_ACCEPT_FINISH").is_ok();
    let review_only = std::env::var("KADRA_ACCEPT_REVIEW_ONLY").is_ok();
    let settings = std::env::var("KADRA_ACCEPT_SETTINGS")
        .ok()
        .map(PathBuf::from);

    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(".kadra.json").is_file())
        .collect();
    dirs.sort();

    for dir in dirs {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let ffmpeg = Ffmpeg::discover(&[binaries()]).unwrap();
        let engine = match Engine::new(ffmpeg, &[binaries()], &dir) {
            Ok(engine) => engine,
            Err(error) => {
                println!("## {name}\nillisible : {error}\n");
                continue;
            }
        };

        if let Some(settings) = &settings {
            engine.set_styles_file(settings.join("caption-styles.json"));
        }

        if finish {
            let on = serde_json::json!({ "type": "set_project", "finish": Finish::default() });
            engine
                .edit(serde_json::from_value(on).unwrap(), Origin::Mcp)
                .unwrap();
            let whooshes = engine.sync_whooshes(Origin::Mcp).await.unwrap();
            println!("(finition : {whooshes} whooshs)");
        }

        let project = engine.state().project;
        println!(
            "## {name} — {:.1} s, {}x{}",
            project.duration(),
            project.width,
            project.height
        );

        match engine.review_edit().await {
            Ok(report) => {
                println!("review : {} / 100", report.score);
                for issue in report.errors.iter().chain(&report.warnings) {
                    println!(
                        "  {:?} {:?} : {}",
                        issue.severity, issue.code, issue.message
                    );
                }
            }
            Err(error) => println!("review impossible : {error}"),
        }

        if review_only {
            println!();
            continue;
        }

        let export = Quality::Export(ExportOptions::new(Preset::Project));
        let job = match engine.start_render(export, None) {
            Ok(job) => job,
            Err(error) => {
                println!("export impossible : {error}\n");
                continue;
            }
        };

        let mut done = None;
        for _ in 0..7200 {
            let job = engine.jobs().get(job.id).unwrap();
            if !matches!(job.status, JobStatus::Running) {
                done = Some(job);
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }

        match done {
            Some(job) if job.status == JobStatus::Done => {
                let (lufs, peak) = loudness(&dir.join(job.output.unwrap())).unwrap();
                let ok = (lufs + 14.0).abs() <= 1.0 && peak <= -1.0;
                println!(
                    "export : {lufs:.1} LUFS, pic vrai {peak:.1} dBTP {}\n",
                    if ok { "OK" } else { "HORS CIBLE" }
                );
            }
            Some(job) => println!("export {:?} : {:?}\n", job.status, job.error),
            None => println!("export trop long\n"),
        }
    }
}
