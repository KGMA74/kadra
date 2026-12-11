//! Outils, ressources et prompts exposés à Claude.

use std::{future::Future, path::Path, sync::Arc};

use base64::{prelude::BASE64_STANDARD, Engine as _};
use kadra_core::{
    command::Origin,
    intent::{EditIntent, TextPatch},
    model::MediaItem,
    render::{Preset, Quality},
    Engine, Result,
};
use rmcp::{
    handler::server::wrapper::Parameters,
    model::{
        CallToolResult, ContentBlock, Implementation, ListResourceTemplatesResult,
        ListResourcesResult, PaginatedRequestParams, PromptMessage, ReadResourceRequestParams,
        ReadResourceResponse, ReadResourceResult, Resource, ResourceContents, ResourceTemplate,
        Role, ServerCapabilities, ServerConfig,
    },
    prompt, prompt_handler, prompt_router,
    schemars::JsonSchema,
    service::RequestContext,
    tool, tool_handler, tool_router, ErrorData, RoleServer, ServerHandler,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

const INSTRUCTIONS: &str = "\
Kadra est un éditeur de vidéos verticales (1080×1920, 60 s environ). Tu modifies la \
timeline ouverte à l'écran de l'utilisateur, qui voit chaque changement et peut l'annuler.
- Tous les temps sont en secondes. `start` est la position sur la timeline ; `in_point` et \
`out_point` sont les bornes dans le fichier source.
- Commence par get_project. Les identifiants changent après une coupe : relis le projet.
- Deux clips d'une même piste ne peuvent pas se chevaucher : déplace dans le bon ordre, ou \
supprime avec ripple=true pour resserrer.
- Vérifie le résultat visuel avec get_frame.
- import_media et export attendent l'accord de l'utilisateur dans l'application.";

#[derive(Clone)]
pub struct KadraServer {
    engine: Arc<Engine>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct PathArgs {
    /// Chemin du fichier, relatif au dossier du projet.
    path: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FrameArgs {
    /// Instant sur la timeline, en secondes.
    time: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SilenceArgs {
    /// Média à analyser : les silences sont en temps du fichier source.
    media_id: Option<Uuid>,
    /// Clip à analyser : les silences sont en temps de la timeline, prêts pour split_clip.
    clip_id: Option<Uuid>,
    /// Niveau sous lequel c'est un silence, en dB (défaut -35).
    threshold_db: Option<f64>,
    /// Durée minimale d'un silence, en secondes (défaut 0.4).
    min_duration: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct MediaArgs {
    media_id: Uuid,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AddClipArgs {
    media_id: Uuid,
    /// Par défaut : piste vidéo, ou piste voix pour un fichier audio. À préciser pour la musique.
    track_id: Option<Uuid>,
    /// Position sur la timeline (par défaut : à la fin de la piste).
    start: Option<f64>,
    /// Début dans le fichier source (défaut 0).
    in_point: Option<f64>,
    /// Fin dans le fichier source (par défaut : fin du fichier).
    out_point: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RemoveClipArgs {
    clip_id: Uuid,
    /// Avance les clips suivants de la même piste pour combler le trou (défaut false).
    #[serde(default)]
    ripple: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct MoveClipArgs {
    clip_id: Uuid,
    /// Nouvelle position sur la timeline, en secondes.
    start: f64,
    /// Piste de destination (par défaut : inchangée).
    track_id: Option<Uuid>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TrimClipArgs {
    clip_id: Uuid,
    /// Les valeurs absentes ne changent pas. Pour rogner le début sans décaler l'image,
    /// ajoute la même durée à start et in_point.
    start: Option<f64>,
    in_point: Option<f64>,
    out_point: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SplitClipArgs {
    clip_id: Uuid,
    /// Instant de la coupe sur la timeline, en secondes.
    at: f64,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AddTextArgs {
    /// Texte affiché. Pas de retour à la ligne automatique : insère des \n, une vingtaine
    /// de caractères par ligne à la taille par défaut.
    content: String,
    /// Position sur la timeline, en secondes.
    start: f64,
    /// Durée d'affichage, en secondes.
    duration: f64,
    /// Piste de texte (par défaut : la première).
    track_id: Option<Uuid>,
    /// Taille en pixels, sur 1080 de large (défaut 84).
    size: Option<f64>,
    /// Couleur #RRGGBB (défaut blanc).
    color: Option<String>,
    /// Fond #RRGGBB ou #RRGGBBAA ; chaîne vide pour aucun (défaut aucun).
    background: Option<String>,
    /// Contour en pixels (défaut 6).
    outline: Option<f64>,
    /// Couleur du contour (défaut noir).
    outline_color: Option<String>,
    /// Centre du texte, de 0 (gauche) à 1 (droite) (défaut 0.5).
    x: Option<f64>,
    /// Centre du texte, de 0 (haut) à 1 (bas) (défaut 0.6). L'interface de Shorts couvre le
    /// bas de l'image : évite au-delà de 0.65.
    y: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct UpdateTextArgs {
    clip_id: Uuid,
    content: Option<String>,
    size: Option<f64>,
    color: Option<String>,
    /// Chaîne vide pour retirer le fond.
    background: Option<String>,
    outline: Option<f64>,
    outline_color: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetAudioArgs {
    clip_id: Uuid,
    /// De -60 à +12 dB.
    volume_db: Option<f64>,
    /// Fondu d'ouverture en secondes (image et son).
    fade_in: Option<f64>,
    /// Fondu de fermeture en secondes (image et son).
    fade_out: Option<f64>,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
enum PresetArg {
    #[serde(rename = "shorts_9x16")]
    Shorts,
    #[serde(rename = "youtube_16x9")]
    Youtube,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ExportArgs {
    preset: PresetArg,
    /// Nom du fichier sans extension (par défaut : nom du projet).
    file_name: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct JobArgs {
    job_id: Uuid,
}

#[derive(Serialize)]
struct Done {
    label: String,
}

impl KadraServer {
    pub fn new(engine: Arc<Engine>) -> Self {
        Self { engine }
    }

    /// Exécute un outil et l'inscrit au journal.
    async fn run<T: Serialize>(
        &self,
        tool: &str,
        summary: impl Into<String>,
        edit: bool,
        work: impl Future<Output = Result<T>>,
    ) -> CallToolResult {
        let outcome = work
            .await
            .and_then(|value| Ok(serde_json::to_string(&value)?));
        self.report(tool, summary.into(), edit, outcome.map(ContentBlock::text))
    }

    fn report(
        &self,
        tool: &str,
        summary: String,
        edit: bool,
        outcome: Result<ContentBlock>,
    ) -> CallToolResult {
        match outcome {
            Ok(content) => {
                self.engine.log(tool, summary, true, edit);
                CallToolResult::success(vec![content])
            }
            Err(error) => {
                let message = error.to_string();
                let line = if summary.is_empty() {
                    message.clone()
                } else {
                    format!("{summary} : {message}")
                };
                self.engine.log(tool, line, false, false);
                CallToolResult::error(vec![ContentBlock::text(message)])
            }
        }
    }

    async fn edit(&self, tool: &str, summary: String, intent: EditIntent) -> CallToolResult {
        let work = async { self.engine.edit(intent, Origin::Mcp) };
        self.run(tool, summary, true, work).await
    }

    fn project(&self) -> Value {
        let state = self.engine.state();
        json!({
            "revision": state.revision,
            "duration": state.duration,
            "project": state.project,
        })
    }

    /// Nom lisible d'un clip, pour le journal.
    fn clip_name(&self, id: Uuid) -> String {
        let project = self.engine.state().project;
        let Ok((_, clip)) = project.clip(id) else {
            return "clip inconnu".into();
        };
        match (&clip.text, clip.media_id.map(|id| project.media(id))) {
            (Some(text), _) => format!("« {} »", text.content.replace('\n', " ")),
            (None, Some(Ok(media))) => media.file_name(),
            _ => "clip".into(),
        }
    }

    fn media_name(&self, id: Uuid) -> String {
        let project = self.engine.state().project;
        project
            .media(id)
            .map_or_else(|_| "média inconnu".into(), MediaItem::file_name)
    }

    async fn silences(&self, args: SilenceArgs) -> Result<Value> {
        let threshold = args.threshold_db.unwrap_or(-35.0);
        let min_duration = args.min_duration.unwrap_or(0.4);
        match (args.media_id, args.clip_id) {
            (Some(media_id), None) => {
                let silences = self
                    .engine
                    .detect_silences(media_id, threshold, min_duration)
                    .await?;
                Ok(json!({ "time": "media", "silences": silences }))
            }
            (None, Some(clip_id)) => {
                let project = self.engine.state().project;
                let clip = project.clip(clip_id)?.1.clone();
                let media_id = clip
                    .media_id
                    .ok_or_else(|| kadra_core::Error::invalid("un clip de texte n'a pas de son"))?;
                let silences: Vec<Value> = self
                    .engine
                    .detect_silences(media_id, threshold, min_duration)
                    .await?
                    .into_iter()
                    .map(|s| (s.start.max(clip.in_point), s.end.min(clip.out_point)))
                    .filter(|(start, end)| end > start)
                    .map(|(start, end)| {
                        let offset = clip.start - clip.in_point;
                        json!({ "start": start + offset, "end": end + offset })
                    })
                    .collect();
                Ok(json!({ "time": "timeline", "silences": silences }))
            }
            _ => Err(kadra_core::Error::invalid(
                "précise media_id ou clip_id, l'un des deux",
            )),
        }
    }
}

#[tool_router]
impl KadraServer {
    // --- Lecture ----------------------------------------------------------

    #[tool(
        description = "Projet complet : pistes, clips, médias et durée.",
        annotations(read_only_hint = true)
    )]
    async fn get_project(&self) -> CallToolResult {
        self.run("get_project", "", false, async { Ok(self.project()) })
            .await
    }

    #[tool(
        description = "Médias importés, avec durée, dimensions et présence de son.",
        annotations(read_only_hint = true)
    )]
    async fn list_media(&self) -> CallToolResult {
        let work = async { Ok(self.engine.state().project.media) };
        self.run("list_media", "", false, work).await
    }

    #[tool(
        description = "Inspecte un fichier du dossier du projet sans l'importer.",
        annotations(read_only_hint = true)
    )]
    async fn probe_media(&self, Parameters(args): Parameters<PathArgs>) -> CallToolResult {
        let work = self.engine.probe(Path::new(&args.path));
        self.run("probe_media", &args.path, false, work).await
    }

    #[tool(
        description = "Image PNG de la timeline à un instant donné, textes compris.",
        annotations(read_only_hint = true)
    )]
    async fn get_frame(&self, Parameters(args): Parameters<FrameArgs>) -> CallToolResult {
        let image = self
            .engine
            .frame_png(args.time)
            .await
            .map(|png| ContentBlock::image(BASE64_STANDARD.encode(png), "image/png"));
        self.report("get_frame", format!("à {:.2} s", args.time), false, image)
    }

    // --- Analyse ----------------------------------------------------------

    #[tool(
        description = "Détecte les silences d'un média (temps du fichier) ou d'un clip (temps \
                       de la timeline).",
        annotations(read_only_hint = true)
    )]
    async fn detect_silences(&self, Parameters(args): Parameters<SilenceArgs>) -> CallToolResult {
        let name = match (args.media_id, args.clip_id) {
            (Some(id), _) => self.media_name(id),
            (None, Some(id)) => self.clip_name(id),
            _ => String::new(),
        };
        self.run("detect_silences", name, false, self.silences(args))
            .await
    }

    #[tool(
        description = "Mesure le volume perçu d'un média : LUFS intégrés, plage et crête. \
                       Un short vise environ -14 LUFS.",
        annotations(read_only_hint = true)
    )]
    async fn loudness(&self, Parameters(args): Parameters<MediaArgs>) -> CallToolResult {
        let name = self.media_name(args.media_id);
        let work = self.engine.loudness(args.media_id);
        self.run("loudness", name, false, work).await
    }

    // --- Édition ----------------------------------------------------------

    #[tool(
        description = "Importe un fichier du dossier du projet. L'utilisateur doit accepter \
                       dans l'application ; ne redemande pas s'il refuse."
    )]
    async fn import_media(&self, Parameters(args): Parameters<PathArgs>) -> CallToolResult {
        let work = async {
            let path = Path::new(&args.path);
            // Un chemin refusé l'est avant de déranger l'utilisateur.
            self.engine.probe(path).await?;
            self.engine
                .confirm("Importer ce fichier ?".into(), args.path.clone())
                .await?;
            self.engine.import_media(path, Origin::Mcp).await
        };
        self.run("import_media", &args.path, true, work).await
    }

    #[tool(description = "Place un média sur la timeline. Retourne l'identifiant du clip.")]
    async fn add_clip(&self, Parameters(a): Parameters<AddClipArgs>) -> CallToolResult {
        let summary = self.media_name(a.media_id);
        let intent = EditIntent::AddClip {
            media_id: a.media_id,
            track_id: a.track_id,
            start: a.start,
            in_point: a.in_point,
            out_point: a.out_point,
        };
        self.edit("add_clip", summary, intent).await
    }

    #[tool(description = "Supprime un clip de la timeline.")]
    async fn remove_clip(&self, Parameters(a): Parameters<RemoveClipArgs>) -> CallToolResult {
        let suffix = if a.ripple { " en resserrant" } else { "" };
        let summary = format!("{}{suffix}", self.clip_name(a.clip_id));
        let intent = EditIntent::RemoveClip {
            clip_id: a.clip_id,
            ripple: a.ripple,
        };
        self.edit("remove_clip", summary, intent).await
    }

    #[tool(description = "Déplace un clip dans le temps, ou vers une autre piste du même type.")]
    async fn move_clip(&self, Parameters(a): Parameters<MoveClipArgs>) -> CallToolResult {
        let summary = format!("{} à {:.2} s", self.clip_name(a.clip_id), a.start);
        let intent = EditIntent::MoveClip {
            clip_id: a.clip_id,
            track_id: a.track_id,
            start: a.start,
        };
        self.edit("move_clip", summary, intent).await
    }

    #[tool(description = "Change les bornes d'un clip.")]
    async fn trim_clip(&self, Parameters(a): Parameters<TrimClipArgs>) -> CallToolResult {
        let summary = self.clip_name(a.clip_id);
        let intent = EditIntent::TrimClip {
            clip_id: a.clip_id,
            start: a.start,
            in_point: a.in_point,
            out_point: a.out_point,
        };
        self.edit("trim_clip", summary, intent).await
    }

    #[tool(
        description = "Coupe un clip en deux. La partie gauche garde son identifiant ; celui \
                       de la partie droite est retourné."
    )]
    async fn split_clip(&self, Parameters(a): Parameters<SplitClipArgs>) -> CallToolResult {
        let summary = format!("{} à {:.2} s", self.clip_name(a.clip_id), a.at);
        let intent = EditIntent::SplitClip {
            clip_id: a.clip_id,
            at: a.at,
        };
        self.edit("split_clip", summary, intent).await
    }

    #[tool(description = "Ajoute un texte (titre, sous-titre). Retourne l'identifiant du clip.")]
    async fn add_text(&self, Parameters(a): Parameters<AddTextArgs>) -> CallToolResult {
        let summary = format!("« {} » à {:.2} s", a.content.replace('\n', " "), a.start);
        let intent = EditIntent::AddText {
            track_id: a.track_id,
            start: a.start,
            duration: a.duration,
            style: TextPatch {
                content: Some(a.content),
                size: a.size,
                color: a.color,
                background: a.background,
                outline: a.outline,
                outline_color: a.outline_color,
                x: a.x,
                y: a.y,
            },
        };
        self.edit("add_text", summary, intent).await
    }

    #[tool(
        description = "Modifie un texte. Les valeurs absentes ne changent pas. Pour le temps, \
                       utilise move_clip et trim_clip."
    )]
    async fn update_text(&self, Parameters(a): Parameters<UpdateTextArgs>) -> CallToolResult {
        let summary = self.clip_name(a.clip_id);
        let intent = EditIntent::UpdateText {
            clip_id: a.clip_id,
            style: TextPatch {
                content: a.content,
                size: a.size,
                color: a.color,
                background: a.background,
                outline: a.outline,
                outline_color: a.outline_color,
                x: a.x,
                y: a.y,
            },
        };
        self.edit("update_text", summary, intent).await
    }

    #[tool(description = "Règle le volume et les fondus d'un clip.")]
    async fn set_audio(&self, Parameters(a): Parameters<SetAudioArgs>) -> CallToolResult {
        let summary = self.clip_name(a.clip_id);
        let intent = EditIntent::SetAudio {
            clip_id: a.clip_id,
            volume_db: a.volume_db,
            fade_in: a.fade_in,
            fade_out: a.fade_out,
        };
        self.edit("set_audio", summary, intent).await
    }

    #[tool(
        description = "Annule la dernière modification, y compris celle de l'utilisateur : \
                       vérifie que c'est bien la tienne."
    )]
    async fn undo(&self) -> CallToolResult {
        let work = async { self.engine.undo().map(|label| Done { label }) };
        self.run("undo", "", true, work).await
    }

    #[tool(description = "Rétablit la dernière modification annulée.")]
    async fn redo(&self) -> CallToolResult {
        let work = async { self.engine.redo().map(|label| Done { label }) };
        self.run("redo", "", true, work).await
    }

    // --- Rendu ------------------------------------------------------------

    #[tool(
        description = "Lance un rendu rapide 540p dans le cache. Retourne une tâche à suivre \
                       avec get_job."
    )]
    async fn render_preview(&self) -> CallToolResult {
        let work = async { self.engine.start_render(Quality::Preview, None) };
        self.run("render_preview", "", false, work).await
    }

    #[tool(
        description = "Exporte la vidéo finale dans le dossier exports du projet. \
                       L'utilisateur doit accepter dans l'application. Retourne une tâche à \
                       suivre avec get_job."
    )]
    async fn export(&self, Parameters(args): Parameters<ExportArgs>) -> CallToolResult {
        let (preset, label) = match args.preset {
            PresetArg::Shorts => (Preset::Shorts, "Shorts 1080×1920"),
            PresetArg::Youtube => (Preset::Youtube, "YouTube 1920×1080"),
        };
        let work = async {
            self.engine
                .confirm("Exporter la vidéo ?".into(), label.into())
                .await?;
            self.engine
                .start_render(Quality::Export(preset), args.file_name.as_deref())
        };
        self.run("export", label, false, work).await
    }

    #[tool(
        description = "Avancement d'un rendu : statut, progression (0 à 1) et fichier produit.",
        annotations(read_only_hint = true)
    )]
    async fn get_job(&self, Parameters(args): Parameters<JobArgs>) -> CallToolResult {
        // Interrogé en boucle : seuls les échecs méritent le journal.
        match self.engine.jobs().get(args.job_id) {
            Ok(job) => CallToolResult::success(vec![ContentBlock::text(json!(job).to_string())]),
            Err(error) => self.report("get_job", String::new(), false, Err(error)),
        }
    }
}

#[prompt_router]
impl KadraServer {
    #[prompt(
        name = "caler_la_voix",
        description = "Caler la voix sur les scènes : chaque phrase démarre avec la scène \
                       qu'elle raconte."
    )]
    async fn align_voice(&self) -> Vec<PromptMessage> {
        vec![PromptMessage::new_text(
            Role::User,
            "Cale la voix off sur les scènes de mon montage.\n\
             1. Lis le projet avec get_project et repère les clips de la piste Voix et de la \
             piste Vidéo.\n\
             2. Repère les pauses entre les phrases avec detect_silences sur chaque clip de \
             voix (clip_id).\n\
             3. Regarde chaque scène avec get_frame. Tu n'entends pas la voix : si tu ne sais \
             pas quelle phrase va avec quelle scène, demande-moi avant de modifier quoi que ce \
             soit.\n\
             4. Coupe la voix au milieu des pauses (split_clip), puis déplace chaque phrase au \
             début de sa scène (move_clip), de la dernière à la première quand tu décales vers \
             la droite.\n\
             5. Si une phrase dépasse sa scène, dis-le-moi plutôt que de la tronquer.\n\
             Termine par un résumé des déplacements.",
        )]
    }

    #[prompt(
        name = "couper_les_silences",
        description = "Couper les silences de la voix et resserrer la piste."
    )]
    async fn cut_silences(&self) -> Vec<PromptMessage> {
        vec![PromptMessage::new_text(
            Role::User,
            "Coupe les silences de ma voix off.\n\
             1. Lis le projet avec get_project et prends les clips de la piste Voix.\n\
             2. Pour chaque clip, appelle detect_silences avec son clip_id.\n\
             3. Garde 0,1 s de respiration de chaque côté d'un silence ; ignore ceux de moins \
             de 0,4 s.\n\
             4. Traite les silences du dernier au premier, pour que les temps restent justes : \
             split_clip à la fin du silence, split_clip à son début, puis remove_clip du \
             morceau central avec ripple=true.\n\
             5. Vérifie avec get_project. Les autres pistes ne bougent pas : signale-moi les \
             décalages avec les scènes et les textes.\n\
             Termine par la durée gagnée.",
        )]
    }
}

#[tool_handler]
#[prompt_handler]
impl ServerHandler for KadraServer {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_prompts()
            .enable_resources()
            .build();
        ServerConfig::new(capabilities)
            .with_server_info(
                Implementation::new("kadra", env!("CARGO_PKG_VERSION")).with_title("Kadra"),
            )
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListResourcesResult, ErrorData> {
        let project = Resource::new("kadra://project", "Projet")
            .with_description("Timeline et médias du projet ouvert")
            .with_mime_type("application/json");
        let media = self.engine.state().project.media;
        let resources = std::iter::once(project)
            .chain(media.iter().map(|m| {
                Resource::new(format!("kadra://media/{}", m.id), m.file_name())
                    .with_mime_type("application/json")
            }))
            .collect();
        Ok(ListResourcesResult::with_all_items(resources))
    }

    async fn list_resource_templates(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListResourceTemplatesResult, ErrorData> {
        let media = ResourceTemplate::new("kadra://media/{id}", "Média")
            .with_description("Fiche d'un média importé")
            .with_mime_type("application/json");
        Ok(ListResourceTemplatesResult::with_all_items(vec![media]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<ReadResourceResponse, ErrorData> {
        let unknown = || ErrorData::resource_not_found("ressource inconnue", None);
        let value = match request.uri.strip_prefix("kadra://") {
            Some("project") => self.project(),
            Some(path) => {
                let id = path.strip_prefix("media/").ok_or_else(unknown)?;
                let id = Uuid::parse_str(id).map_err(|_| unknown())?;
                let project = self.engine.state().project;
                json!(project.media(id).map_err(|_| unknown())?)
            }
            None => return Err(unknown()),
        };
        let contents = ResourceContents::text(value.to_string(), request.uri)
            .with_mime_type("application/json");
        Ok(ReadResourceResult::new(vec![contents]).into())
    }
}
