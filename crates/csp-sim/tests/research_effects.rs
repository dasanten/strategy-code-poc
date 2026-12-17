//! What known topics do in the running game (T135.5, `docs/context/research.md`: Improvement topic,
//! Topics): each effect at level 0, 1 and 5, for the realm whose residents do the work or hold the
//! building. What the Workplace amounts card says is held to what is made in
//! `workplace_amounts.rs`, with the factor in.

mod build_common;

use std::sync::Arc;

use build_common::*;
use csp_shared::balance::{
    CROP_ROTATION_FOOD_GAIN, IRON_PLOUGHS_FOOD_GAIN, STONE_WALL_STRENGTH, WORK_SKILL_MAX,
};
use csp_shared::terrain::Terrain;
use csp_shared::world::{
    BuildingKind, Carriage, Good, ResidentOrder, ResourceKind, ResourceNode, SkillName, Topic,
    WallMaterial, WorldState,
};
use csp_sim::combat::attack_order;
use csp_sim::queries::balance::{build_work, construction_learned, work_learned};
use csp_sim::queries::carriages::{carriage_capacity, most_carriage_capacity};
use csp_sim::research::effects::{improvement_factor, most_improvement_factor};
use csp_sim::tick::Scratch;
use csp_sim::walking::Walking;
use csp_sim::world::step_world;
use serde_json::json;

use crate::workplace_amounts::a_worker_of_a_realm_that_knows_makes_that_much as made_knowing;

const LEVELS: [u32; 3] = [0, 1, 5];

/// What a realm knowing `topic` at `level` knows: nothing at level 0.
fn known(topic: Topic, level: u32) -> Vec<(Topic, u32)> {
    if level == 0 {
        vec![]
    } else {
        vec![(topic, level)]
    }
}

/// Lets realm r1 know `topic` at `level`.
fn r1_knows(world: &mut WorldState, topic: Topic, level: u32) {
    world.research.entry("r1".into()).or_default().known.extend(known(topic, level));
}

#[track_caller]
fn about(got: f64, want: f64, within: f64) {
    assert!((got - want).abs() <= within * want.abs().max(1.0), "{got} is not about {want}");
}

/// Forestry and Deep mining make their workplaces' workers make more, by their realm's level;
/// what the card says is what is made (`made_knowing` holds the two to each other).
#[test]
fn forestry_and_deep_mining_make_more_at_their_workplaces_at_levels_0_1_and_5() {
    for (name, kind, good, topic) in [
        ("lumberCamp", BuildingKind::LumberCamp, Good::Wood, Topic::Forestry),
        ("quarry", BuildingKind::Quarry, Good::Stone, Topic::DeepMining),
        ("mine", BuildingKind::Mine, Good::IronOre, Topic::DeepMining),
    ] {
        let made: Vec<f64> = LEVELS
            .iter()
            .map(|&level| made_knowing(name, kind, good, None, &known(topic, level), 4))
            .collect();
        for (i, &level) in LEVELS.iter().enumerate() {
            // Whole units at a time: within a unit of the factor's share.
            let want = made[0] * improvement_factor(topic, level);
            assert!((made[i] - want).abs() <= 1.0 + 1e-6, "{name} level {level}: {made:?}");
        }
        assert!(made[0] < made[1] && made[1] < made[2], "{name}: {made:?}");
    }
}

/// Crop rotation and Iron ploughs each raise Food per farmer one step; a lumber camp's Wood stays.
#[test]
fn crop_rotation_and_iron_ploughs_raise_food_per_farmer_one_step_each() {
    let farm = |known: &[(Topic, u32)]| {
        made_knowing("farm", BuildingKind::Farm, Good::Food, None, known, 4)
    };
    let plain = farm(&[]);
    let rotated = farm(&[(Topic::CropRotation, 1)]);
    let both = farm(&[(Topic::CropRotation, 1), (Topic::IronPloughs, 1)]);
    assert!((rotated - plain * (1.0 + CROP_ROTATION_FOOD_GAIN)).abs() <= 1.0);
    assert!((both - plain * (1.0 + CROP_ROTATION_FOOD_GAIN + IRON_PLOUGHS_FOOD_GAIN)).abs() <= 1.0);
    let wood = made_knowing(
        "lumberCamp",
        BuildingKind::LumberCamp,
        Good::Wood,
        None,
        &[(Topic::CropRotation, 1), (Topic::IronPloughs, 1)],
        4,
    );
    assert_eq!(
        wood,
        made_knowing("lumberCamp", BuildingKind::LumberCamp, Good::Wood, None, &[], 4)
    );
}

/// Realm r1 with w1 on a forest node at (3, 3), building a lumber camp there.
fn builder(level_of: impl Fn(Topic) -> u32) -> (WorldState, csp_shared::terrain::TerrainMap) {
    let mut terrain = plains(16);
    terrain.tiles[3 * 16 + 3] = Terrain::Forest as u8;
    let mut world = empty_world(&plains(16));
    world.nodes.push(ResourceNode {
        id: "n1".into(),
        kind: ResourceKind::Forest,
        x: 3.0,
        y: 3.0,
        richness: Default::default(),
        stock: None,
    });
    world.realms.push(realm("r1", 7, "w1"));
    resident(&mut world, "w1", 3.0, 3.0);
    for topic in [Topic::BuildingMethods, Topic::Teaching] {
        r1_knows(&mut world, topic, level_of(topic));
    }
    let mut orders = Orders::default();
    let o = json!({ "kind": "build", "residentId": "w1", "building": "lumberCamp" });
    order(&mut world, &mut orders, &player(7), o, &terrain).unwrap();
    (world, terrain)
}

fn site_work(world: &WorldState) -> f64 {
    world.buildings.iter().find_map(|b| b.site.as_ref()).map(|s| s.work).unwrap()
}

/// Building methods makes its realm's builders put in more work a tick.
#[test]
fn building_methods_makes_building_faster_at_levels_0_1_and_5() {
    for level in LEVELS {
        let (mut world, terrain) = builder(|t| if t == Topic::BuildingMethods { level } else { 0 });
        let per = build_work(&world.residents[0], world.tick as f64);
        let before = site_work(&world);
        run(&mut world, &terrain, 10);
        let factor = improvement_factor(Topic::BuildingMethods, level);
        // What they learn meanwhile adds a little to the pace.
        about(site_work(&world) - before, 10.0 * per * factor, 1e-3);
    }
}

/// Teaching makes its realm's residents learn skills faster by doing: Construction at a site,
/// Woodcutting at a lumber camp, never past the most a skill reaches.
#[test]
fn teaching_makes_skills_learned_by_doing_faster_at_levels_0_1_and_5() {
    for level in LEVELS {
        let factor = improvement_factor(Topic::Teaching, level);
        let (mut world, terrain) = builder(|t| if t == Topic::Teaching { level } else { 0 });
        let had = world.residents[0].skills.get(&SkillName::Construction).copied().unwrap_or(0.0);
        let per = construction_learned(&world.residents[0], world.tick as f64);
        run(&mut world, &terrain, 10);
        let now = world.residents[0].skills[&SkillName::Construction];
        about(now - had, 10.0 * per * factor, 1e-9);

        // At a workplace, by its work skill; one short of the most learns only what is left.
        let mut world = empty_world(&plains(16));
        world.realms.push(realm("r1", 7, "w1"));
        r1_knows(&mut world, Topic::Teaching, level);
        resident(&mut world, "w1", 2.0, 2.0);
        world.buildings.push(building("b1", BuildingKind::Farm, 2.0, 2.0));
        let mut orders = Orders::default();
        let o = json!({ "kind": "workAt", "residentId": "w1" });
        order(&mut world, &mut orders, &player(7), o, &plains(16)).unwrap();
        let r = &world.residents[0];
        let had = r.skills.get(&SkillName::Farming).copied().unwrap_or(0.0);
        let per = work_learned(r, SkillName::Farming, world.tick as f64);
        run(&mut world, &plains(16), 10);
        about(world.residents[0].skills[&SkillName::Farming] - had, 10.0 * per * factor, 1e-6);
        world.residents[0].skills.insert(SkillName::Farming, WORK_SKILL_MAX - 1e-6);
        run(&mut world, &plains(16), 1);
        assert!(world.residents[0].skills[&SkillName::Farming] <= WORK_SKILL_MAX + 1e-9);
    }
}

/// A stone wall of realm r1 at (4, 4), struck by r2's b9 from (4, 3) for 40 ticks: the damage done.
fn damage_to_a_wall_of_a_realm_that_knows(level: u32) -> f64 {
    let terrain = plains(16);
    let mut world = empty_world(&terrain);
    world.realms.push(realm("r1", 7, "w1"));
    r1_knows(&mut world, Topic::Fortification, level);
    let mut wall = building("t", BuildingKind::Wall, 4.0, 4.0);
    wall.material = Some(WallMaterial::Stone);
    wall.realm_id = Some("r1".into());
    world.buildings.push(wall);
    world.realms.push(realm("r2", 8, "b9"));
    world.residents.push(new_resident("b9", Some("r2"), 4.0, 3.0));
    world.residents.last_mut().unwrap().order =
        Some(ResidentOrder::Attack(attack_order("t", false, false)));
    let mut walking = Walking::without_budget(Arc::new(terrain.clone()));
    let mut scratch = Scratch::default();
    for _ in 0..40 {
        world.residents[0].hunger = 100.0;
        // The striker's Combat stays as it was, so each blow is as hard as the first.
        world.residents[0].skills.clear();
        step_world(&mut world, &terrain, &mut scratch, Some(&mut walking), None);
    }
    let wall = world.buildings.iter().find(|b| b.id == "t").expect("the wall stands");
    let damage = wall.damage.expect("blows landed");
    assert!(damage < STONE_WALL_STRENGTH.wall);
    damage
}

/// Fortification makes each blow on its realm's walls do less, so they hold out longer.
#[test]
fn fortification_makes_walls_hold_out_longer_at_levels_0_1_and_5() {
    let plain = damage_to_a_wall_of_a_realm_that_knows(0);
    for level in LEVELS {
        let damage = damage_to_a_wall_of_a_realm_that_knows(level);
        about(damage, plain / improvement_factor(Topic::Fortification, level), 1e-9);
    }
}

/// Wagon making makes its realm's carriages hold more, never past what any carriage can.
#[test]
fn wagon_making_makes_carriages_hold_more_at_levels_0_1_and_5() {
    let carriage: Carriage = serde_json::from_value(json!({
        "id": "k1", "realmId": "r1", "cityId": null, "x": 1.0, "y": 1.0, "horseId": null,
        "load": {}
    }))
    .unwrap();
    let plain = carriage_capacity(&WorldState::default(), &carriage);
    for level in LEVELS {
        let mut world = WorldState::default();
        r1_knows(&mut world, Topic::WagonMaking, level);
        let holds = carriage_capacity(&world, &carriage);
        about(holds, plain * improvement_factor(Topic::WagonMaking, level), 1e-12);
        assert!(holds < most_carriage_capacity());
    }
    // Another realm's knowledge is not its.
    let mut world = WorldState::default();
    world.research.entry("r2".into()).or_default().known.insert(Topic::WagonMaking, 5);
    assert_eq!(carriage_capacity(&world, &carriage), plain);
    assert!(
        most_improvement_factor(Topic::WagonMaking) > improvement_factor(Topic::WagonMaking, 50)
    );
}
