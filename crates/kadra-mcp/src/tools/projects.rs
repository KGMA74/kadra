//! Outils des projets : en créer un, en changer, savoir où il est.

use kadra_core::{
    engine::NewProject,
    storage::{EXPORT_DIR, MEDIA_DIR},
};

use super::*;

#[tool_router(router = project_tools, vis = "pub(super)")]
impl KadraServer {
    #[tool(
        description = "The user's projects, most recent first, with their folder. open marks the \
                       one on screen, which every other tool edits.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn list_projects(&self) -> CallToolResult {
        self.run("list_projects", "", false, async { self.engine.projects() })
            .await
    }

    #[tool(
        description = "Open another project in the app, instead of the current one, which is \
                       saved first. The user may have to accept. Every identifier changes: call \
                       get_project next. The undo history of the current project is lost.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn open_project(&self, Parameters(args): Parameters<OpenProjectArgs>) -> CallToolResult {
        let work = self.engine.switch_project(args.project.trim());
        self.run("open_project", &args.project, false, work).await
    }

    #[tool(
        description = "Create an empty project in the user's projects folder and open it. Vertical \
                       1080×1920 at 30 fps unless told otherwise. The user may have to accept. \
                       Returns its folder: files copied into it can be imported with a relative \
                       path.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn create_project(
        &self,
        Parameters(args): Parameters<CreateProjectArgs>,
    ) -> CallToolResult {
        let summary = format!("« {} »", args.name.trim());
        let work = self.engine.create_project(NewProject {
            name: args.name,
            width: args.width,
            height: args.height,
            fps: args.fps,
        });

        self.run("create_project", summary, false, work).await
    }

    #[tool(
        description = "Absolute path of the open project's folder, with its media and exports \
                       folders.",
        annotations(
            read_only_hint = true,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn get_project_folder(&self) -> CallToolResult {
        let work = async {
            let dir = self.engine.dir();
            Ok(json!({
                "folder": dir,
                "media": dir.join(MEDIA_DIR),
                "exports": dir.join(EXPORT_DIR),
            }))
        };

        self.run("get_project_folder", "", false, work).await
    }
}
