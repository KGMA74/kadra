//! Finition : les whooshs de la piste « SFX » suivent-ils encore les coupes ?

use super::*;
use crate::model::{
    finish::{whoosh_times, SFX_TRACK, WHOOSH_LEAD},
    TrackKind,
};

/// Écart toléré entre un whoosh et sa coupe : un whoosh déplacé à la main reste le sien.
const SLACK: f64 = 0.15;

pub(super) fn check(inputs: &Inputs) -> Vec<Issue> {
    let project = inputs.project;
    if !project.finish.as_ref().is_some_and(|f| f.whoosh) {
        return Vec::new();
    }

    let peaks: Vec<f64> = project
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Audio && t.name == SFX_TRACK)
        .flat_map(|t| &t.clips)
        .map(|clip| clip.start - clip.in_point + WHOOSH_LEAD)
        .collect();

    let missing: Vec<f64> = whoosh_times(project)
        .into_iter()
        .filter(|cut| !peaks.iter().any(|peak| (peak - cut).abs() <= SLACK))
        .collect();

    let Some(first) = missing.first() else {
        return Vec::new();
    };

    let message = format!(
        "{} transition or scene entrance{} without a whoosh, first at {first:.1} s: the cuts \
         changed since the finish placed them. Call set_project with finish again to redo the \
         SFX track.",
        missing.len(),
        if missing.len() > 1 { "s" } else { "" }
    );
    vec![Issue::new(IssueCode::WhooshOff, message).during(*first, *first + WHOOSH_LEAD)]
}
