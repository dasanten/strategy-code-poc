//! Who joins a founded daughter (`CONTEXT.md`: Founding).

use csp_shared::world::{ResidentOrder, Tile, WalkOrder, WorldState};

use crate::names::{resident_names_taken, unique_name};
use crate::residents::RESIDENT_NAMES;
use crate::world_index::city_by_id;

/// One sent after a founded daughter with what it lacks joins it (`CONTEXT.md`: Founding; Daniel,
/// 2026-11-19, #1438): theirs from now, like the party's members, they walk to its town hall, and
/// it puts what they carry to use. Where somebody there has the name the game gave them, they get a
/// free one, as a drifter does (Game-given names).
pub(super) fn join_daughter(world: &mut WorldState, i: usize, daughter: &str) {
    let hall = city_by_id(world, daughter)
        .and_then(|c| crate::queries::city::town_hall_of(world, c))
        .map(|h| Tile { x: h.x, y: h.y });
    let taken = resident_names_taken(world, None, Some(daughter));
    let r = &mut world.residents[i];
    if r.game_name == Some(true) {
        r.name = unique_name(&r.name, &taken, &RESIDENT_NAMES);
    }
    r.city_id = Some(daughter.to_string());
    crate::world_index::residents_moved();
    r.script = None;
    r.order = hall.map(|target| {
        ResidentOrder::WalkTo(WalkOrder { target, path: None, progress: 0.0, army: None })
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::game_names_unique;
    use crate::test_support::{add_city, plains, resident};
    use crate::world::create_world;

    /// Mother c1 with Wren (r1), and its daughter c2 with another Wren (r2) and an Edda (r3), all
    /// named by the game.
    fn mother_and_daughter() -> WorldState {
        let mut world = create_world(&plains(64), 1);
        add_city(&mut world, "c1", None, 10.0, 10.0);
        add_city(&mut world, "c2", None, 40.0, 40.0);
        for (id, name, city) in [("r1", "Wren", "c1"), ("r2", "Wren", "c2"), ("r3", "Edda", "c2")] {
            let mut r = resident(id);
            (r.name, r.game_name, r.city_id) = (name.into(), Some(true), Some(city.into()));
            world.residents.push(r);
        }
        world
    }

    /// The one of `id` joins c2; their name then.
    fn joined(world: &mut WorldState, id: &str) -> String {
        let i = world.residents.iter().position(|r| r.id == id).expect("one of the mother's");
        join_daughter(world, i, "c2");
        let r = &world.residents[i];
        assert_eq!(r.city_id.as_deref(), Some("c2"));
        assert!(matches!(&r.order, Some(ResidentOrder::WalkTo(o)) if o.target.x == 40.0));
        r.name.clone()
    }

    /// `CONTEXT.md`, Game-given names: no two of one city share one (bug #1825).
    #[test]
    fn one_whose_name_somebody_there_has_gets_a_free_one() {
        let mut world = mother_and_daughter();
        let name = joined(&mut world, "r1");
        assert_eq!(game_names_unique(&world), []);
        assert!(!["Wren", "Edda"].contains(&name.as_str()), "{name}");
        assert_eq!(world.residents[world.residents.len() - 2].name, "Wren", "they keep theirs");
    }

    #[test]
    fn one_whose_name_is_free_there_or_not_the_games_keeps_it() {
        let mut world = mother_and_daughter();
        let n = world.residents.len();
        world.residents[n - 3].name = "Ivo".into();
        assert_eq!(joined(&mut world, "r1"), "Ivo");
        let mut world = mother_and_daughter();
        world.residents[n - 3].game_name = None;
        assert_eq!(joined(&mut world, "r1"), "Wren");
        assert_eq!(game_names_unique(&world), []);
    }
}
