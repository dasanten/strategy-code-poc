//! What the year run writes to `GAME_YEAR_TRACE`: a line a game day for each NPC city, one for each
//! resident who starves, and one a game hour for those named in `GAME_YEAR_WHO`.

use csp_shared::terrain::{wrap_distance, TerrainMap};
use csp_shared::time::TICKS_PER_GAME_DAY;
use csp_shared::world::WorldState;

use super::{npc_city_ids, people_of};

/// Ticks between two lines for each resident named in `GAME_YEAR_WHO`: a game hour.
pub const TRACE_WHO_TICKS: u64 = 60;

/// One line for each resident named in `GAME_YEAR_WHO` (ids, comma-separated), to
/// `GAME_YEAR_TRACE`: where they are, how fed, what they carry, their job and what they do.
pub fn trace_who(out: &mut impl std::io::Write, world: &WorldState, who: &[String]) {
    for id in who {
        let Some(r) = world.residents.iter().find(|r| &r.id == id) else { continue };
        let job = r.city_id.as_ref().and_then(|c| world.city_plans.get(c)?.jobs.get(id));
        let short = |s: String| s.chars().take(200).collect::<String>();
        // The trade run they are on, as its trader or one of its escort.
        let run = r
            .city_id
            .as_ref()
            .and_then(|c| world.city_plans.get(c)?.traders.as_ref())
            .and_then(|t| t.iter().find(|t| &t.resident_id == id || t.escort_ids.contains(id)));
        let _ = writeln!(
            out,
            "t{} {id} at=({:.0},{:.0}) hunger={:.1} health={:.0} down={:?} carried={:?} \
             job={job:?} run={run:?} order={} script={}",
            world.tick,
            r.x,
            r.y,
            r.hunger,
            r.health,
            r.down_until,
            r.carried,
            short(format!("{:?}", r.order)),
            short(format!("{:?}", r.script)),
        );
    }
}

/// One line for each resident who starved this tick, to `GAME_YEAR_TRACE` if set: their city,
/// their job there, how far from its home they died, what they carried and what they were doing.
pub fn trace_deaths(
    out: &mut impl std::io::Write,
    world: &WorldState,
    terrain: &TerrainMap,
    died: &[csp_shared::world::Resident],
) {
    for r in died {
        let Some(city) = r.city_id.as_deref() else { continue };
        let job = world.city_plans.get(city).and_then(|p| p.jobs.get(&r.id));
        let from_home = crate::npc_behaviour::npc_home(world, city).map(|h| {
            wrap_distance(terrain.size, (h.x as i32, h.y as i32), (r.x as i32, r.y as i32))
        });
        let order = format!("{:?}", r.order);
        let _ = writeln!(
            out,
            "t{} died {} {city} job={job:?} from_home={from_home:?} at=({:.0},{:.0}) \
             carried={:?} order={}",
            world.tick,
            r.id,
            r.x,
            r.y,
            r.carried,
            order.chars().take(400).collect::<String>(),
        );
    }
}

/// One line a game day for each NPC city, to `GAME_YEAR_TRACE` if set: what holds back its
/// founding, what it builds, and what it holds against its reserve.
pub fn trace_day(
    out: &mut impl std::io::Write,
    world: &WorldState,
    terrain: &TerrainMap,
    day: usize,
) {
    use crate::npc_chain::own_workplaces;
    use crate::npc_founding::{founding_lacks, short_for_founding};
    use crate::queries::names::{good_name, held, kind_name};
    use crate::queries::npc_trade::{npc_city_stock, npc_reserve};
    use csp_shared::world::{CityJobKind, Good};
    for id in npc_city_ids(world) {
        let city = world.cities.iter().find(|c| c.id == id).expect("a city");
        let home = crate::npc_behaviour::npc_home(world, &id);
        let short: Vec<&str> = short_for_founding(world, city, home, terrain.size)
            .into_iter()
            .map(good_name)
            .collect();
        let lacks: Vec<String> = founding_lacks(world, city, home, terrain.size)
            .into_iter()
            .map(|s| format!("{}:{:.2}", good_name(s.good), s.share))
            .collect();
        let plan = world.city_plans.get(&id);
        let jobs =
            |k: CityJobKind| plan.map_or(0, |p| p.jobs.values().filter(|j| j.kind == k).count());
        let project = plan.and_then(|p| p.project.as_ref()).map(|p| format!("{p:?}"));
        let places: Vec<String> = own_workplaces(world, city)
            .into_iter()
            .map(|b| format!("{}{}", kind_name(b.kind), if b.site.is_some() { "*" } else { "" }))
            .collect();
        let stock = npc_city_stock(world, city);
        let reserve = npc_reserve(world, city);
        let goods: Vec<String> = [
            Good::Food,
            Good::Coins,
            Good::Wood,
            Good::Stone,
            Good::IronOre,
            Good::Iron,
            Good::Spear,
        ]
        .into_iter()
        .map(|g| format!("{}={:.0}/{:.0}", good_name(g), held(&stock, g), held(&reserve, g)))
        .collect();
        let _ = writeln!(
            out,
            "d{day} {id} {} n={} idle={} work={} build={} full_since={:?} short={short:?} \
             lacks={lacks:?} goods={goods:?} places={places:?} project={project:?}",
            city.name,
            people_of(world, &id),
            jobs(CityJobKind::Idle),
            jobs(CityJobKind::Work),
            jobs(CityJobKind::Build),
            plan.and_then(|p| p.full_since).map(|t| (t / TICKS_PER_GAME_DAY) as i64),
        );
    }
}
