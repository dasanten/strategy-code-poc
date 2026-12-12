//! A node another NPC city began its workplace on (`CONTEXT.md`: NPC city; #1908). Two cities can
//! pick the same free node while it is free; the first to get there lays its workplace out, and
//! it is one of that city's (`City.workplace_ids`). The node is no longer free for the other: it
//! gives its project there up, and its builders there stop. Otherwise both crews build the one
//! site, and each city, seeing only its own residents' memory, sends a fetcher of its own
//! (`one-fetcher-at-a-time`).

use csp_shared::world::{City, CityProject, WorldState};
use serde_json::{Map, Value};

use crate::npc_growth::project_site;
use crate::queries::names::kind_of;

/// Whether the building `id` is a workplace of an NPC city other than `city_id`.
fn another_citys_workplace(world: &WorldState, city_id: &str, id: &str) -> bool {
    // all: a resting city's workplace is its own as much as an awake one's.
    world.cities.iter().any(|c| {
        c.id != city_id && c.workplace_ids.as_ref().is_some_and(|ids| ids.iter().any(|w| w == id))
    })
}

/// Whether the site of a city's project is a workplace another NPC city began.
pub(super) fn begun_by_another_city(
    world: &WorldState,
    city: &City,
    project: &CityProject,
) -> bool {
    let CityProject::Build { building, x, y, material } = project else { return false };
    project_site(world, *building, *material, *x, *y)
        .is_some_and(|site| another_citys_workplace(world, &city.id, &site.id))
}

/// Whether a builder of `city_id` by the Build default, whose memory this is, builds a site another
/// NPC city began: the one they joined, or on their way the one at the tile they make for.
pub(super) fn builds_for_another_city(
    world: &WorldState,
    city_id: &str,
    memory: &Map<String, Value>,
) -> bool {
    let site = memory.get("siteId").and_then(Value::as_str).map(str::to_string).or_else(|| {
        let at = memory.get("at")?;
        let (x, y) = (at.get("x")?.as_f64()?, at.get("y")?.as_f64()?);
        let kind = memory.get("building").and_then(Value::as_str).and_then(kind_of)?;
        Some(project_site(world, kind, None, x, y)?.id.clone())
    });
    site.is_some_and(|site| another_citys_workplace(world, city_id, &site))
}
