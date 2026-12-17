//! What known topics do (`docs/context/research.md`: Improvement topic, Topics; T135.5): the
//! factors the rules multiply by. Each is worked out from the levels of the realm whose residents
//! do the work or hold the building (its "knower", `knowledge`), so a rule asks one function here
//! and never the topic table.
//!
//! The pure forms take a topic's level (`Levels`), so the client asks the same numbers of the
//! rules module with its own realm's levels (`research_factors`).

use csp_shared::balance::{
    CONSTRUCTION_SKILL_MAX, CROP_ROTATION_FOOD_GAIN, IRON_PLOUGHS_FOOD_GAIN, LEVEL_GAIN_SHRINK,
    WORK_SKILL_MAX,
};
use csp_shared::world::{
    Building, BuildingKind, Carriage, Resident, SkillName, Topic, TrainingSubject, WorldState,
};
use serde::Serialize;

use super::knowledge::{knower_of_building, knower_of_resident, level_of};
use super::tree::gain_up_to;
use crate::queries::balance::{
    build_work, construction_learned, skill_of, subject_parts, subject_value, training_ceiling,
    training_gain, work_learned,
};

/// A realm's level of each topic: 0 for one it doesn't know.
pub type Levels<'a> = &'a dyn Fn(Topic) -> u32;

/// What knowing an improvement topic at `level` multiplies by: 1 and the gain of all its levels.
pub fn improvement_factor(topic: Topic, level: u32) -> f64 {
    1.0 + gain_up_to(topic, level)
}

/// The most an improvement topic's factor reaches, however many levels: the gains shrink by
/// `LEVEL_GAIN_SHRINK` each, so together they stay under the first's `1 / (1 - shrink)` times.
pub fn most_improvement_factor(topic: Topic) -> f64 {
    1.0 + topic.spec().gain / (1.0 - LEVEL_GAIN_SHRINK)
}

/// What knowing `topic` at `level` gives, as a share more of what it improves: all the levels of
/// an improvement topic, the step of a Food topic; 0 for one not known or that improves nothing.
pub fn topic_gain(topic: Topic, level: u32) -> f64 {
    if level == 0 {
        0.0
    } else if topic == Topic::CropRotation {
        CROP_ROTATION_FOOD_GAIN
    } else if topic == Topic::IronPloughs {
        IRON_PLOUGHS_FOOD_GAIN
    } else {
        // 0 for a topic that only unlocks something.
        gain_up_to(topic, level)
    }
}

/// What a worker's output at a workplace of `kind` is multiplied by: on a farm a step for each of
/// Crop rotation and Iron ploughs known, at a lumber camp Forestry, at a quarry or mine Deep
/// mining; 1 elsewhere (a processing workplace's batches, a by-hand gather).
pub fn output_factor_with(levels: Levels, kind: BuildingKind) -> f64 {
    if kind == BuildingKind::Farm {
        let step = |topic, gain| if levels(topic) > 0 { gain } else { 0.0 };
        1.0 + step(Topic::CropRotation, CROP_ROTATION_FOOD_GAIN)
            + step(Topic::IronPloughs, IRON_PLOUGHS_FOOD_GAIN)
    } else if kind == BuildingKind::LumberCamp {
        improvement_factor(Topic::Forestry, levels(Topic::Forestry))
    } else if matches!(kind, BuildingKind::Quarry | BuildingKind::Mine) {
        improvement_factor(Topic::DeepMining, levels(Topic::DeepMining))
    } else {
        1.0
    }
}

/// The factors a realm's levels give, all of them, as the client's cards use them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResearchFactors {
    /// A farmer's Food (Crop rotation, Iron ploughs).
    pub farm: f64,
    /// A lumber camp's Wood (Forestry).
    pub lumber_camp: f64,
    /// A quarry's Stone and a mine's ore (Deep mining).
    pub quarry: f64,
    pub mine: f64,
    /// Building, tearing down and repairing work (Building methods).
    pub build: f64,
    /// Skills learned, by doing and by training (Teaching).
    pub learn: f64,
    /// How much more a wall, gate or tower takes before it falls (Fortification).
    pub wall: f64,
    /// What a carriage holds (Wagon making).
    pub carry: f64,
}

/// Every factor `levels` give (`ResearchFactors`).
pub fn research_factors(levels: Levels) -> ResearchFactors {
    let of = |topic| improvement_factor(topic, levels(topic));
    ResearchFactors {
        farm: output_factor_with(levels, BuildingKind::Farm),
        lumber_camp: output_factor_with(levels, BuildingKind::LumberCamp),
        quarry: output_factor_with(levels, BuildingKind::Quarry),
        mine: output_factor_with(levels, BuildingKind::Mine),
        build: of(Topic::BuildingMethods),
        learn: of(Topic::Teaching),
        wall: of(Topic::Fortification),
        carry: of(Topic::WagonMaking),
    }
}

/// The level of `topic` known by `knower`, 0 for nobody.
fn level(world: &WorldState, knower: Option<&str>, topic: Topic) -> u32 {
    knower.map_or(0, |k| level_of(world, k, topic))
}

/// What `r`'s output at a workplace of `kind` is multiplied by, by their realm's knowledge
/// (`output_factor_with`).
pub fn output_factor(world: &WorldState, r: &Resident, kind: BuildingKind) -> f64 {
    let knower = knower_of_resident(r);
    output_factor_with(&|t| level(world, knower.as_deref(), t), kind)
}

/// What a city's farmers make is multiplied by, by the knowledge of `knower`, its realm or the NPC
/// city itself: for a planner counting how many farmers feed it.
pub fn farm_factor_of(world: &WorldState, knower: &str) -> f64 {
    output_factor_with(&|t| level_of(world, knower, t), BuildingKind::Farm)
}

/// What `r`'s building, tearing down and repairing work is multiplied by (Building methods).
pub fn build_factor(world: &WorldState, r: &Resident) -> f64 {
    let knower = knower_of_resident(r);
    improvement_factor(
        Topic::BuildingMethods,
        level(world, knower.as_deref(), Topic::BuildingMethods),
    )
}

/// What `r` learns of a skill, by doing or by training, is multiplied by (Teaching).
pub fn learn_factor(world: &WorldState, r: &Resident) -> f64 {
    let knower = knower_of_resident(r);
    improvement_factor(Topic::Teaching, level(world, knower.as_deref(), Topic::Teaching))
}

/// What `r` learns in a tick with their realm's Teaching in: `learned`, the tick's plain gain,
/// times `learn_factor`, but never past `room`, what is left to the most they can reach. A gain
/// `room` already cut stays as it was.
pub fn taught(world: &WorldState, r: &Resident, learned: f64, room: f64) -> f64 {
    if learned <= 0.0 {
        return learned;
    }
    (learned * learn_factor(world, r)).min(room.max(learned))
}

/// What `r` learns of a work skill from a tick of work, gathering or research (`work_learned`),
/// with Teaching in.
pub fn work_taught(world: &WorldState, r: &Resident, skill: SkillName, tick: f64) -> f64 {
    let room = WORK_SKILL_MAX - skill_of(r, skill);
    taught(world, r, work_learned(r, skill, tick), room)
}

/// What `r` learns of Construction from a tick of building, tearing down or repairing
/// (`construction_learned`), with Teaching in.
pub fn construction_taught(world: &WorldState, r: &Resident, tick: f64) -> f64 {
    let room = CONSTRUCTION_SKILL_MAX - skill_of(r, SkillName::Construction);
    taught(world, r, construction_learned(r, tick), room)
}

/// The building work `r` puts in a tick (`build_work`), with Building methods in.
pub fn known_build_work(world: &WorldState, r: &Resident, tick: f64) -> f64 {
    build_work(r, tick) * build_factor(world, r)
}

/// What `trainee` gains in `subject` from a tick with `teacher` (`training_gain`), with Teaching in
/// for a skill; a stat is no skill and gains as it did. Never past what the teacher and the most
/// they can reach allow (`training_ceiling`).
pub fn training_taught(
    world: &WorldState,
    trainee: &Resident,
    teacher: &Resident,
    subject: TrainingSubject,
) -> f64 {
    let tick = world.tick as f64;
    let gain = training_gain(trainee, teacher, subject, tick);
    if subject_parts(subject).is_ok() {
        return gain;
    }
    let room =
        training_ceiling(trainee, teacher, subject, tick) - subject_value(trainee, subject, tick);
    taught(world, trainee, gain, room)
}

/// How many times the plain damage a wall, gate or tower takes before it falls (Fortification,
/// by the realm or NPC city that holds it): a blow on it does that many times less.
pub fn wall_factor(world: &WorldState, wall: &Building) -> f64 {
    let knower = knower_of_building(world, wall);
    improvement_factor(Topic::Fortification, level(world, knower.as_deref(), Topic::Fortification))
}

/// What a carriage holds is multiplied by (Wagon making, by its realm or NPC city).
pub fn carry_factor(world: &WorldState, carriage: &Carriage) -> f64 {
    let knower = carriage.realm_id.as_deref().or(carriage.city_id.as_deref());
    improvement_factor(Topic::WagonMaking, level(world, knower, Topic::WagonMaking))
}

/// What the resident at `ri` learns of Combat from a blow (`combat_learned`), with Teaching in.
pub fn combat_taught(world: &WorldState, ri: usize, tick: f64) -> f64 {
    let r = &world.residents[ri];
    crate::queries::combat::combat_learned(r, tick) * learn_factor(world, r)
}

/// What `r` learns of Driving from a tick of driving or riding (`driving_learned`), with Teaching
/// in.
pub fn driving_taught(world: &WorldState, r: &Resident, tick: f64) -> f64 {
    crate::queries::pace::driving_learned(r, tick) * learn_factor(world, r)
}

/// A blow of `blow` on the wall, gate or tower at `bi` in `world.buildings`, its holder's
/// Fortification in (`wall_factor`): its damage grows, never past its strength. Returns it.
pub fn take_blow(world: &mut WorldState, bi: usize, blow: f64) -> &Building {
    let blow = blow / wall_factor(world, &world.buildings[bi]);
    let b = &mut world.buildings[bi];
    let strength = crate::queries::walls::wall_strength(b);
    b.damage = Some(strength.min(b.damage.unwrap_or(0.0) + blow));
    b
}

/// The Food a plain farmer of `city` makes a game day (`WORK_OUTPUT_PER_DAY`), more for each Food
/// topic its realm, or the NPC city itself, knows: what an NPC planner counts farmers by.
pub fn farm_food_per_day(world: &WorldState, city: &csp_shared::world::City) -> f64 {
    let knower = city.realm_id.as_deref().unwrap_or(&city.id);
    let plain = csp_shared::balance::WORK_OUTPUT_PER_DAY.get("food").unwrap_or(1.0);
    plain * farm_factor_of(world, knower)
}

#[cfg(test)]
mod tests {
    use super::*;
    use csp_shared::balance::LEVEL_GAIN_SHRINK;

    fn at(topic: Topic, n: u32) -> impl Fn(Topic) -> u32 {
        move |t| if t == topic { n } else { 0 }
    }

    #[test]
    fn an_improvement_factor_is_one_at_level_0_and_grows_by_less_each_level() {
        for topic in Topic::ALL.iter().copied().filter(|t| t.spec().improvement()) {
            let gain = topic.spec().gain;
            assert_eq!(improvement_factor(topic, 0), 1.0);
            assert!((improvement_factor(topic, 1) - (1.0 + gain)).abs() < 1e-12);
            let five: f64 = (0..5).map(|i| gain * LEVEL_GAIN_SHRINK.powi(i)).sum();
            assert!((improvement_factor(topic, 5) - (1.0 + five)).abs() < 1e-12);
            assert!(improvement_factor(topic, 60) < most_improvement_factor(topic));
        }
    }

    #[test]
    fn each_topic_moves_only_its_own_factor() {
        let none = research_factors(&|_| 0);
        assert_eq!(
            none,
            ResearchFactors {
                farm: 1.0,
                lumber_camp: 1.0,
                quarry: 1.0,
                mine: 1.0,
                build: 1.0,
                learn: 1.0,
                wall: 1.0,
                carry: 1.0
            }
        );
        let f = |topic| research_factors(&at(topic, 1));
        assert!(f(Topic::Forestry).lumber_camp > 1.0 && f(Topic::Forestry).mine == 1.0);
        assert!(f(Topic::DeepMining).quarry > 1.0 && f(Topic::DeepMining).mine > 1.0);
        assert!(f(Topic::DeepMining).lumber_camp == 1.0);
        assert!(f(Topic::BuildingMethods).build > 1.0 && f(Topic::BuildingMethods).learn == 1.0);
        assert!(f(Topic::Teaching).learn > 1.0 && f(Topic::Teaching).build == 1.0);
        assert!(f(Topic::Fortification).wall > 1.0 && f(Topic::Fortification).carry == 1.0);
        assert!(f(Topic::WagonMaking).carry > 1.0 && f(Topic::WagonMaking).wall == 1.0);
        assert_eq!(f(Topic::Smithing), none);
    }

    #[test]
    fn crop_rotation_and_iron_ploughs_are_one_step_each_on_a_farm_only() {
        let both = |t| u32::from(matches!(t, Topic::CropRotation | Topic::IronPloughs));
        assert_eq!(output_factor_with(&|_| 0, BuildingKind::Farm), 1.0);
        assert_eq!(
            output_factor_with(&at(Topic::CropRotation, 1), BuildingKind::Farm),
            1.0 + CROP_ROTATION_FOOD_GAIN
        );
        assert_eq!(
            output_factor_with(&both, BuildingKind::Farm),
            1.0 + CROP_ROTATION_FOOD_GAIN + IRON_PLOUGHS_FOOD_GAIN
        );
        assert_eq!(output_factor_with(&both, BuildingKind::LumberCamp), 1.0);
        assert_eq!(output_factor_with(&both, BuildingKind::Smelter), 1.0);
    }

    #[test]
    fn taught_never_passes_the_room_left() {
        let mut world = WorldState::default();
        let mut r = crate::test_support::resident("a");
        r.owner = Some("r1".into());
        world.research.entry("r1".into()).or_default().known.insert(Topic::Teaching, 3);
        let f = improvement_factor(Topic::Teaching, 3);
        assert!((taught(&world, &r, 0.01, 1.0) - 0.01 * f).abs() < 1e-12);
        assert_eq!(taught(&world, &r, 0.01, 0.011), 0.011);
        assert_eq!(taught(&world, &r, 0.01, 0.01), 0.01);
        assert_eq!(taught(&world, &r, 0.0, 1.0), 0.0);
    }
}
