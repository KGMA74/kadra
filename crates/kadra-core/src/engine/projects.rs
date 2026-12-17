//! Les projets de l'utilisateur, pour que Claude en crée un ou en change.

use super::{shorts::free_folder, *};

/// Projet trouvé dans le dossier des projets.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectInfo {
    pub id: Uuid,
    pub name: String,

    /// Chemin absolu.
    pub folder: PathBuf,
    pub duration: f64,
    pub width: u32,
    pub height: u32,

    /// Dernier enregistrement, en secondes Unix.
    pub modified: u64,

    /// À l'écran en ce moment.
    pub open: bool,
}

/// Image du projet à créer. Ce qui manque prend la valeur habituelle.
#[derive(Debug, Clone, Default)]
pub struct NewProject {
    pub name: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<u32>,
}

impl Engine {
    /// Dossier où sont rangés les projets.
    pub fn set_projects_dir(&self, dir: PathBuf) {
        let _ = self.projects_dir.set(dir);
    }

    fn projects_dir(&self) -> Result<&Path> {
        self.projects_dir
            .get()
            .map(PathBuf::as_path)
            .ok_or_else(|| Error::invalid("aucun dossier de projets"))
    }

    /// Projets du dossier des projets, leurs shorts, et celui qui est ouvert, du plus
    /// récent au plus ancien. Un projet illisible est passé.
    pub fn projects(&self) -> Result<Vec<ProjectInfo>> {
        let open = self.dir();
        let mut dirs = folders(self.projects_dir()?);
        dirs.push(open.clone());

        let shorts: Vec<PathBuf> = dirs
            .iter()
            .flat_map(|dir| folders(&dir.join(SHORTS_DIR)))
            .collect();
        dirs.extend(shorts);

        let mut dirs: Vec<PathBuf> = dirs
            .iter()
            .filter_map(|dir| dunce::canonicalize(dir).ok())
            .collect();
        dirs.sort();
        dirs.dedup();

        let mut found: Vec<ProjectInfo> = dirs
            .into_iter()
            .filter_map(|dir| {
                let project = if dir == open {
                    self.state().project
                } else {
                    storage::load(&dir).ok()?
                };

                Some(describe(&project, dir, &open))
            })
            .collect();

        found.sort_by_key(|p| std::cmp::Reverse(p.modified));
        Ok(found)
    }

    /// Ouvre un des projets de [`Self::projects`], désigné par son identifiant ou son
    /// dossier, si l'utilisateur est d'accord.
    pub async fn switch_project(self: &Arc<Self>, wanted: &str) -> Result<ProjectInfo> {
        let projects = self.projects()?;
        let matching: Vec<&ProjectInfo> = projects
            .iter()
            .filter(|p| {
                p.id.to_string() == wanted
                    || dunce::canonicalize(wanted).is_ok_and(|d| d == p.folder)
            })
            .collect();

        let target = match matching[..] {
            [] => return Err(Error::invalid(format!("projet introuvable : {wanted}"))),
            [only] => only.clone(),
            // Un dossier copié garde l'identifiant de l'original.
            _ => {
                return Err(Error::invalid(
                    "plusieurs projets ont cet identifiant : donne le dossier",
                ))
            }
        };

        if target.open {
            return Ok(target);
        }

        self.check_idle()?;
        self.confirm(
            "Ouvrir un autre projet ?".into(),
            format!("{} — {}", target.name, target.folder.display()),
        )
        .await?;

        self.check_idle()?;
        self.open_project(&target.folder).await?;

        Ok(self.current())
    }

    /// Crée un projet vide et l'ouvre, si l'utilisateur est d'accord.
    pub async fn create_project(self: &Arc<Self>, new: NewProject) -> Result<ProjectInfo> {
        let mut project = Project::new(new.name.trim());
        // Un nouveau projet a la finition d'office ; `set_project finish: false` l'enlève.
        project.finish = Some(crate::model::Finish::default());
        project.width = new.width.unwrap_or(project.width);
        project.height = new.height.unwrap_or(project.height);
        project.fps = new.fps.unwrap_or(project.fps);
        project.validate()?;

        self.check_idle()?;
        self.confirm("Créer un projet et l'ouvrir ?".into(), project.name.clone())
            .await?;

        self.check_idle()?;
        let parent = self.projects_dir()?;
        let dir = parent.join(free_folder(
            parent,
            &paths::sanitize_file_stem(&project.name),
        ));
        storage::save(&dir, &project)?;
        self.open_project(&dir).await?;

        Ok(self.current())
    }

    pub fn current(&self) -> ProjectInfo {
        let (dir, project) = self.snapshot();
        describe(&project, dir.clone(), &dir)
    }

    /// Changer de projet arrête les tâches : pas question d'interrompre un export.
    fn check_idle(&self) -> Result<()> {
        let busy = self.jobs.list().into_iter().find(|job| {
            job.status == JobStatus::Running
                && !matches!(job.kind, JobKind::Proxy | JobKind::Preview)
        });

        match busy {
            None => Ok(()),
            Some(job) => Err(Error::invalid(format!(
                "une tâche est en cours (« {} ») : attends sa fin avant de changer de projet",
                job.label
            ))),
        }
    }
}

fn describe(project: &Project, folder: PathBuf, open: &Path) -> ProjectInfo {
    let modified = std::fs::metadata(storage::project_file(&folder))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs());

    ProjectInfo {
        id: project.id,
        name: project.name.clone(),
        duration: project.duration(),
        width: project.width,
        height: project.height,
        modified,
        open: folder == open,
        folder,
    }
}

/// Sous-dossiers qui contiennent un projet. Les liens ne sont pas suivis.
fn folders(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|dir| storage::project_file(dir).is_file())
        .collect()
}
