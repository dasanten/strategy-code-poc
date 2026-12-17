//! The locks (`docs/context/research.md`: Starting set, Use, not build; ADR 0050): beginning a
//! building and making a good need their topic, for a Player's realm and an NPC city alike. Every
//! path asks here, so all refuse the same way and name the topic missing. What stands is used by
//! whoever holds it: a workplace a realm couldn't have built makes what its own topic makes.

use csp_shared::world::{
    Building, BuildingKind, CityProject, Good, Resident, Topic, WallMaterial, WorldState,
};

use super::knowledge::{knower_of_resident, knows};

/// The topic a realm must know to begin a building of `kind`, of stone or not (`docs/context/
/// research.md`: Starting set); none for one of the starting set. A wooden wall or gate is of the
/// starting set, a stone one needs Masonry.
pub fn topic_to_build(kind: BuildingKind, stone: bool) -> Option<Topic> {
    if matches!(kind, BuildingKind::Wall | BuildingKind::Gate) && !stone {
        return None;
    }
    Topic::ALL.iter().copied().find(|t| t.spec().builds.contains(&kind))
}

/// The topic a realm must know to make `good`; none for a good of the starting set.
pub fn topic_to_make(good: Good) -> Option<Topic> {
    Topic::ALL.iter().copied().find(|t| t.spec().makes.contains(&good))
}

/// Whether `knower` knows `topic`; nobody (a resident of no realm and no city) knows none.
fn known(world: &WorldState, knower: Option<&str>, topic: Topic) -> bool {
    knower.is_some_and(|k| knows(world, k, topic))
}

/// What a refusal for a missing topic says.
fn needs(topic: Topic) -> String {
    format!("it needs {} first", topic.spec().label)
}

/// Why `knower` can't begin a building of `kind` of `material` (a wall's or gate's): the topic it
/// doesn't know yet, or `None` if it may.
pub fn build_lock(
    world: &WorldState,
    knower: Option<&str>,
    kind: BuildingKind,
    material: Option<WallMaterial>,
) -> Option<String> {
    let topic = topic_to_build(kind, material == Some(WallMaterial::Stone))?;
    (!known(world, knower, topic)).then(|| needs(topic))
}

/// [`build_lock`] for the realm (or NPC city) of the resident who would lay it out.
pub fn build_lock_of(
    world: &WorldState,
    r: &Resident,
    kind: BuildingKind,
    material: Option<WallMaterial>,
) -> Option<String> {
    build_lock(world, knower_of_resident(r).as_deref(), kind, material)
}

/// Whether `workplace` is one `knower` couldn't have begun: one it took over (`docs/context/
/// research.md`: Use, not build).
pub fn taken_over(world: &WorldState, knower: Option<&str>, workplace: &Building) -> bool {
    build_lock(world, knower, workplace.kind, workplace.material).is_some()
}

/// Whether `knower` may make `good` at `workplace`: it knows the good's topic, or the workplace is
/// one it took over and the good is one that workplace's own topic makes (Daniel to confirm: what
/// a workplace "made before" is kept nowhere, so it is what its kind is built for).
pub fn may_make(
    world: &WorldState,
    knower: Option<&str>,
    workplace: &Building,
    good: Good,
) -> bool {
    let Some(topic) = topic_to_make(good) else { return true };
    if known(world, knower, topic) {
        return true;
    }
    taken_over(world, knower, workplace)
        && topic_to_build(workplace.kind, workplace.material == Some(WallMaterial::Stone))
            .is_some_and(|own| own.spec().makes.contains(&good))
}

/// Why the resident can't make `good` at `workplace`: the topic their realm doesn't know yet.
pub fn make_lock(
    world: &WorldState,
    r: &Resident,
    workplace: &Building,
    good: Good,
) -> Option<String> {
    let knower = knower_of_resident(r);
    if may_make(world, knower.as_deref(), workplace, good) {
        return None;
    }
    topic_to_make(good).map(needs)
}

/// Whether `knower` may make `good` anywhere: it knows its topic (a good of the starting set needs
/// none). What an NPC city's reserves, projects and trade ask for.
pub fn can_make(world: &WorldState, knower: &str, good: Good) -> bool {
    topic_to_make(good).is_none_or(|t| knows(world, knower, t))
}

/// Whether an NPC city may not begin its project yet: a building whose topic it doesn't know.
/// Its planner wants nothing it can't begin (`docs/context/research.md`: NPC cities research).
pub fn project_locked(world: &WorldState, city_id: &str, project: &CityProject) -> bool {
    match project {
        CityProject::Build { building, material, .. } => {
            build_lock(world, Some(city_id), *building, *material).is_some()
        }
        CityProject::TearDown { .. } => false,
    }
}

#[cfg(test)]
mod tests;
