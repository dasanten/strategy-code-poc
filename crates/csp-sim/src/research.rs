//! Research (`docs/context/research.md`, ADR 0050): the research order, which makes a grown
//! resident a scholar at the Academy they stand on; each tick's research, in which the scholars'
//! work and the topic's goods go into the realm's progress; and [`topic_finished`], the one place
//! a finished topic or level goes through.
//!
//! What a realm knows is asked of [`knowledge`] (`level_of`, `knows`), never of the world's
//! `research` map directly, so the Trade Organization and other exceptions stay in one place. What
//! the Academy's card says is [`card`].

pub mod books;
pub mod card;
pub mod effects;
pub mod knowledge;
pub mod locks;
pub mod tree;

use std::collections::{HashMap, HashSet};

use csp_shared::balance::{ACADEMY_MAX_SCHOLARS, MAP_SIZE};
use csp_shared::footprint::is_at;
use csp_shared::world::{
    Building, BuildingKind, Good, OrderRequest, RealmEventWhat, ResearchOrder, Resident,
    ResidentOrder, SkillName, Stock, Tile, Topic, TopicLearned, TopicProgress, WorldState,
};

use crate::awake;
use crate::events::record_event;
use crate::order_meta::{OrderMeta, StepGroup};
use crate::order_sender::{ordered_resident, OrderSender};
use crate::queries::balance::skill_of;
use crate::queries::building::{building_at, building_pile_index, CARRYING_A_CHILD};
use crate::queries::names::{held, placed};
use crate::queries::residents::{can_work, stat_value};
use crate::queue::field_str as str_field;
use crate::running::{in_place, no_ties_mut, RunningOrder, Ties};
use crate::script_actions::{arg_as, ActionGroup, Request, ScriptAction};
use crate::script_views::ScriptType;
use crate::world_index::{building_index, resident_index};

pub use knowledge::{
    academy_holder, knower_of_building, knower_of_resident, knows, level_of, next_level,
};
pub use tree::{gain_up_to, level_cost, level_gain, researched_elsewhere, topic_problem};

/// The topic a value names, if it names one.
pub fn topic_of(name: &str) -> Option<Topic> {
    Topic::ALL.iter().copied().find(|t| t.name() == name)
}

/// A finished, standing Academy.
pub fn is_academy(b: &Building) -> bool {
    b.kind == BuildingKind::Academy && b.site.is_none() && crate::ruins::standing(b)
}

/// The residents researching at an Academy, standing on it, in the order of the residents.
// all: who researches there, resting or not.
pub fn scholars_of<'w>(world: &'w WorldState, academy: &Building) -> Vec<&'w Resident> {
    world
        .residents
        .iter()
        .filter(|r| {
            matches!(&r.order, Some(ResidentOrder::Research(o)) if o.building_id == academy.id)
                && is_at((r.x as i32, r.y as i32), placed(academy), MAP_SIZE)
        })
        .collect()
}

/// Checks a research order (`docs/context/research.md`: Scholar): a grown resident of the
/// sender's researches at the finished Academy of their realm they stand on, up to
/// `ACADEMY_MAX_SCHOLARS` there. A topic named becomes the Academy's.
pub fn validate_research(
    world: &WorldState,
    sender: &OrderSender,
    order: &OrderRequest,
) -> Option<String> {
    let Some(ri) = ordered_resident(world, sender, str_field(order, "residentId")) else {
        return Some("not one of your residents".into());
    };
    let r = &world.residents[ri];
    if !can_work(r.born_at, world.tick as f64) {
        return Some("children can’t research".into());
    }
    if r.carrying.is_some() {
        return Some(CARRYING_A_CHILD.into());
    }
    let here = building_at(world, r.x as i32, r.y as i32, MAP_SIZE);
    let Some(academy) = here.filter(|b| b.kind == BuildingKind::Academy) else {
        return Some("stand on an Academy to research there".into());
    };
    if academy.site.is_some() {
        return Some("it is still a construction site".into());
    }
    if !crate::ruins::standing(academy) {
        return Some("it is a ruin".into());
    }
    let knower = knower_of_resident(r);
    if knower.is_none() {
        return Some("only a realm's residents research".into());
    }
    if academy_holder(world, academy).is_some_and(|h| Some(h) != knower) {
        return Some("another realm's scholars hold this Academy".into());
    }
    let topic = match order.fields.get("topic").filter(|v| !v.is_null()) {
        None => None,
        Some(v) => match v.as_str().and_then(topic_of) {
            Some(t) => Some(t),
            None => return Some("no such topic".into()),
        },
    };
    if let (Some(topic), Some(knower)) = (topic, knower.as_deref()) {
        if let Some(problem) = topic_problem(world, knower, topic) {
            return Some(problem);
        }
        if researched_elsewhere(world, knower, topic, &academy.id) {
            let label = topic.spec().label;
            return Some(format!("another Academy of the realm researches {label}"));
        }
    }
    // Without a topic named they take up the Academy's, which may be worked elsewhere by now.
    if let (None, Some(t), Some(knower)) = (topic, academy.topic, knower.as_deref()) {
        if researched_elsewhere(world, knower, t, &academy.id) {
            let label = t.spec().label;
            return Some(format!("another Academy of the realm researches {label}"));
        }
    }
    let already =
        matches!(&r.order, Some(ResidentOrder::Research(o)) if o.building_id == academy.id);
    if already && (topic.is_none() || topic == academy.topic) {
        return Some("already researching here".into());
    }
    if !already && scholars_of(world, academy).len() as f64 >= ACADEMY_MAX_SCHOLARS {
        return Some(format!("it already has {ACADEMY_MAX_SCHOLARS} scholars"));
    }
    None
}

/// Makes the resident a scholar at the Academy they stand on; a topic named becomes the Academy's.
pub fn apply_research(world: &mut WorldState, order: &OrderRequest) {
    let id = str_field(order, "residentId");
    let Some(ri) = id.and_then(|id| resident_index(world, id)) else { return };
    let (x, y) = (world.residents[ri].x, world.residents[ri].y);
    let Some(academy) = building_at(world, x as i32, y as i32, MAP_SIZE) else { return };
    if academy.kind != BuildingKind::Academy {
        return;
    }
    let academy_id = academy.id.clone();
    let topic = str_field(order, "topic").and_then(topic_of);
    if let (Some(topic), Some(ai)) = (topic, building_index(world, &academy_id)) {
        world.buildings[ai].topic = Some(topic);
    }
    world.residents[ri].order =
        Some(ResidentOrder::Research(ResearchOrder { building_id: academy_id, at: Tile { x, y } }));
}

pub(crate) static RESEARCH_META: OrderMeta = OrderMeta::fns(
    "research",
    |w, s, o, _| validate_research(w, s, o),
    |w, _, o, _| apply_research(w, o),
)
.queue_step(StepGroup::Work)
.never_ends()
.gets_off_first()
.adults_only()
.npc_city()
.blocked_carrying_child()
.goes_on_until_stopped()
.script(&[RESEARCH_ACTION]);

const RESEARCH_ACTION: ScriptAction = ScriptAction {
    name: "research",
    group: ActionGroup::Work,
    request: Request::Fields(&[arg_as("topic?", "topic")]),
    cost: 10.0,
    description: "Research at the Academy of my realm on my tile, as one of its scholars (room for 6); naming a topic, like \"mining\", makes it the Academy's. Its scholars research the Academy's topic while its goods are in their hands or on its pile, and wait while it has none.",
    returns: ScriptType::String,
};

impl RunningOrder for ResearchOrder {
    in_place!();
    fn ties(&self) -> Ties<'_> {
        Ties { refills_at: Some((&self.building_id, None)), ..Ties::NONE }
    }
    no_ties_mut!();
}

/// The work a scholar puts into research per tick (`docs/context/research.md`: Scholarship): 1 at
/// average Intellect and no Scholarship, in proportion to Intellect, plus `SCHOLARSHIP_EFFECT` a
/// point of Scholarship, up to `SCHOLARSHIP_LIMIT`.
pub fn research_work(r: &Resident, tick: f64) -> f64 {
    use csp_shared::balance::{INTELLECT_AVERAGE, SCHOLARSHIP_EFFECT, SCHOLARSHIP_LIMIT};
    use csp_shared::world::StatName;
    let intellect = stat_value(r, StatName::Intellect, tick) / INTELLECT_AVERAGE;
    let skill = skill_of(r, SkillName::Scholarship) * SCHOLARSHIP_EFFECT;
    intellect * (1.0 + SCHOLARSHIP_LIMIT.min(skill))
}

/// The goods a level still lacks for `work` more of its work, beyond what it used up, of its `cost`
/// (work and goods, [`books::cost_at`]; `docs/context/research.md`: Cost of a topic): in step
/// with the work, in whole units, each used up as the work reaches it ([`goods_due`]), so goods
/// used always match the progress made.
pub fn goods_for(cost: &(f64, Stock), progress: &TopicProgress, work: f64) -> Stock {
    let (total, goods) = cost;
    let total = *total;
    goods
        .iter()
        .map(|(&g, &n)| {
            (g, (goods_due(n, progress.work + work, total) - held(&progress.used, g)).max(0.0))
        })
        .filter(|&(_, n)| n > 0.0)
        .collect()
}

/// The whole units of a good of which a level takes `units` that `work` of its `total` work has
/// used up: each unit is used up as the work enters its share, so a unit ahead.
pub fn goods_due(units: f64, work: f64, total: f64) -> f64 {
    (units * (work / total).min(1.0) - 1e-9).ceil().max(0.0)
}

/// What an Academy has of a good for its topic: on its pile and in its scholars' hands.
pub fn held_at(world: &WorldState, academy: &Building, good: Good) -> f64 {
    let pile =
        building_pile_index(world, academy).map_or(0.0, |p| held(&world.piles[p].goods, good));
    pile + scholars_of(world, academy).iter().map(|r| held(&r.carried, good)).sum::<f64>()
}

/// What a realm knew and its progress go with the realm when it ends: one new after a Leader death
/// with no heir has another id and knows the starting set only (`docs/context/research.md`:
/// Knowing a topic). An NPC city's stay while the city stands.
fn forget_ended_realms(world: &mut WorldState) {
    let gone: Vec<String> = world
        .research
        .keys()
        .filter(|k| !world.realms.iter().any(|r| &r.id == *k))
        .filter(|k| crate::world_index::city_by_id(world, k).is_none())
        .cloned()
        .collect();
    for knower in gone {
        world.research.shift_remove(&knower);
    }
    let mut research = std::mem::take(&mut world.research);
    for r in research.values_mut() {
        r.researched.retain(|id, _| building_index(world, id).is_some());
    }
    world.research = research;
}

/// Research, each tick (`docs/context/research.md`: Progress, Fetching for an Academy). A scholar
/// who has left the Academy, whose Academy is gone, not finished, a ruin or another realm's now,
/// or who would be one scholar too many there stops. The others research the Academy's topic: their
/// work goes into the realm's progress on its next level and uses up the goods that go with it,
/// from the Academy's pile and then the scholars' hands. Lacking any of them the research stops,
/// nothing is used and nothing learned; the default script fetches a load. A finished level goes
/// through [`topic_finished`]. First, what a realm that ended knew goes with it.
pub fn step_research(world: &mut WorldState, scratch: &mut crate::tick::Scratch) {
    forget_ended_realms(world);
    let tick = world.tick as f64;
    let mut crews: Vec<(usize, Vec<usize>)> = Vec::new();
    // Each Academy's scholars so far, and the realm they hold it for.
    let mut counts: HashMap<String, (usize, Option<String>)> = HashMap::new();
    for i in awake::resident_indices(world) {
        let r = &world.residents[i];
        let Some(ResidentOrder::Research(o)) = &r.order else { continue };
        let knower = knower_of_resident(r);
        let (count, holder) = counts.get(&o.building_id).cloned().unwrap_or((0, None));
        let place = building_index(world, &o.building_id).filter(|&b| {
            let academy = &world.buildings[b];
            is_academy(academy)
                && is_at((r.x as i32, r.y as i32), placed(academy), MAP_SIZE)
                && (count as f64) < ACADEMY_MAX_SCHOLARS
                && knower.is_some()
                && (holder.is_none() || holder == knower)
        });
        let Some(b) = place else {
            world.residents[i].order = None;
            continue;
        };
        counts.insert(o.building_id.clone(), (count + 1, knower));
        match crews.iter_mut().find(|(at, _)| *at == b) {
            Some((_, scholars)) => scholars.push(i),
            None => crews.push((b, vec![i])),
        }
    }
    // A realm's topics worked on this tick: one Academy each, a resting city's first, then the
    // first awake (One topic per Academy).
    let mut worked: HashSet<(String, Topic)> =
        crate::resting::research::worked_at_rest(world).into_iter().collect();
    for (b, scholars) in crews {
        research_at(world, scratch, b, &scholars, tick, &mut worked);
    }
}

/// A tick of research by `scholars` at the Academy at `b` (`step_research`).
fn research_at(
    world: &mut WorldState,
    scratch: &mut crate::tick::Scratch,
    b: usize,
    scholars: &[usize],
    tick: f64,
    worked: &mut HashSet<(String, Topic)>,
) {
    let academy = &world.buildings[b];
    let Some(topic) = academy.topic else { return }; // they wait for a topic
    let Some(knower) = knower_of_resident(&world.residents[scholars[0]]) else { return };
    if !worked.insert((knower.clone(), topic)) {
        return; // another of the realm's Academies works on it
    }
    if topic_problem(world, &knower, topic).is_some() {
        return; // known by now: they wait for another
    }
    let level = next_level(world, &knower, topic);
    let cost = books::cost_at(world, academy, topic, level);
    let total = cost.0;
    let progress = world
        .research
        .get(&knower)
        .and_then(|r| r.progress.get(&topic))
        .cloned()
        .unwrap_or_default();
    let pace: f64 = scholars.iter().map(|&i| research_work(&world.residents[i], tick)).sum();
    let work = pace.min(total - progress.work).max(0.0);
    let need = goods_for(&cost, &progress, work);
    let academy = &world.buildings[b];
    if need.iter().any(|(&g, &n)| held_at(world, academy, g) + 1e-9 < n) {
        return; // stopped for lack of a good: the default script fetches it
    }
    let academy = academy.clone();
    use_up(world, &academy, &need);
    for &i in scholars {
        let learned =
            effects::work_taught(world, &world.residents[i], SkillName::Scholarship, tick);
        let had = skill_of(&world.residents[i], SkillName::Scholarship);
        world.residents[i].skills.insert(SkillName::Scholarship, had + learned);
    }
    let entry = world.research.entry(knower.clone()).or_default();
    *entry.researched.entry(academy.id.clone()).or_default() += work;
    let p = entry.progress.entry(topic).or_default();
    p.work = (p.work + work).min(total);
    for (g, n) in need {
        *p.used.entry(g).or_insert(0.0) += n;
    }
    if p.work >= total - 1e-9 {
        topic_finished(world, scratch, &knower, topic, &academy.id);
    }
}

/// Takes `need` from an Academy's pile first, then from its scholars' hands, the most laden first.
/// The caller has checked it is all there.
// all: an empty pile goes, wherever it lies.
fn use_up(world: &mut WorldState, academy: &Building, need: &Stock) {
    let pile = building_pile_index(world, academy);
    let scholars: Vec<String> = scholars_of(world, academy).iter().map(|r| r.id.clone()).collect();
    for (&good, &units) in need {
        let mut left = units;
        let mut take_from = |stock: &mut Stock| {
            let take = left.min(held(stock, good));
            if take <= 0.0 {
                return;
            }
            if held(stock, good) > take + 1e-12 {
                *stock.entry(good).or_insert(0.0) -= take;
            } else {
                stock.shift_remove(&good);
            }
            left -= take;
        };
        if let Some(p) = pile {
            take_from(&mut world.piles[p].goods);
        }
        let mut carriers: Vec<usize> =
            scholars.iter().filter_map(|id| resident_index(world, id)).collect();
        carriers.sort_by(|&a, &b| {
            let (x, y) =
                (held(&world.residents[b].carried, good), held(&world.residents[a].carried, good));
            x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal)
        });
        for i in carriers {
            take_from(&mut world.residents[i].carried);
        }
    }
    world.piles.retain(|p| p.goods.values().any(|&n| n > 0.0));
}

/// A realm finished a level of a topic at the Academy `academy_id` (`docs/context/research.md`:
/// Knowing a topic): it knows the topic, at that level, in each of its cities and for good; its
/// progress on it is gone, its realm log says so once, and its Academies on an unlocking topic it
/// now knows have none until another is picked. The one place a finished topic goes through: what a
/// topic gives reads [`level_of`]. Its scholars write a Book of it, on the Academy's pile
/// ([`books::write_book`]).
pub fn topic_finished(
    world: &mut WorldState,
    scratch: &mut crate::tick::Scratch,
    knower: &str,
    topic: Topic,
    academy_id: &str,
) {
    // Its cities, resting or measuring, wake before it is known (`resting::changes`).
    crate::resting::changes::topic_known(world, scratch, knower, topic);
    let level = next_level(world, knower, topic);
    let entry = world.research.entry(knower.to_string()).or_default();
    entry.progress.shift_remove(&topic);
    entry.known.insert(topic, level);
    books::write_book(world, topic, level, academy_id);
    // An improvement topic goes on to its next level where it is (Improvement topic).
    let unlocking = !topic.spec().improvement();
    // all: the realm's Academies, resting or not.
    for i in 0..world.buildings.len() {
        let b = &world.buildings[i];
        if unlocking
            && b.kind == BuildingKind::Academy
            && b.topic == Some(topic)
            && (b.id == academy_id || academy_holder(world, b).as_deref() == Some(knower))
        {
            world.buildings[i].topic = None;
        }
    }
    let (x, y) = building_index(world, academy_id)
        .map_or((0.0, 0.0), |b| (world.buildings[b].x, world.buildings[b].y));
    record_event(
        world,
        Some(knower),
        RealmEventWhat::TopicLearned(TopicLearned {
            topic,
            level,
            building_id: academy_id.to_string(),
            x,
            y,
        }),
    );
}

/// What a scholar fetches for their Academy (`docs/context/research.md`: Fetching for an Academy):
/// the goods its topic still uses of which it holds less than a unit, on its pile and in its
/// scholars' hands, each up to what the level still uses, as much of them as fits in `resident`'s
/// hands. Empty while it holds enough of each, without a topic, and when nothing fits.
pub fn input_to_fetch(world: &WorldState, academy: &Building, resident: &Resident) -> Stock {
    use crate::queries::balance::carry_capacity;
    use crate::queries::residents::{good_weight, stock_weight};
    let (Some(topic), Some(knower)) = (academy.topic, knower_of_resident(resident)) else {
        return Stock::new();
    };
    if topic_problem(world, &knower, topic).is_some() {
        return Stock::new();
    }
    let level = next_level(world, &knower, topic);
    let cost = books::cost_at(world, academy, topic, level);
    let progress = world
        .research
        .get(&knower)
        .and_then(|r| r.progress.get(&topic))
        .cloned()
        .unwrap_or_default();
    let left = goods_for(&cost, &progress, cost.0);
    let book = books::book_to_fetch(world, &knower, academy, topic, level);
    let mut short: Vec<(Good, f64)> = left
        .into_iter()
        .filter_map(|(g, n)| {
            let has = held_at(world, academy, g);
            (has < n.min(1.0)).then(|| (g, (n - has).ceil()))
        })
        .collect();
    // A Book that helps, from a storage of the realm (Book).
    short.extend(book.map(|g| (g, 1.0)));
    let mut room = carry_capacity(resident, world.tick as f64) - stock_weight(&resident.carried);
    let mut load = Stock::new();
    let each = short.len().max(1) as f64;
    let share = room / each;
    for (g, n) in short {
        let units = n.min((share.min(room) / good_weight(g) + 1e-9).floor());
        if units >= 1.0 {
            room -= units * good_weight(g);
            load.insert(g, units);
        }
    }
    load
}

/// How far `knower` has come on the next level of `topic`, as a share from 0 to 1; None for an
/// unlocking topic it knows. A Book that comes late can make the level cost less than the work
/// already put in: that is all of it, 1.
pub fn progress_share(world: &WorldState, knower: &str, topic: Topic) -> Option<f64> {
    if topic_problem(world, knower, topic).is_some() {
        return None;
    }
    let (total, _) = books::topic_cost(world, knower, topic);
    let work =
        world.research.get(knower).and_then(|r| r.progress.get(&topic)).map_or(0.0, |p| p.work);
    Some((work / total).min(1.0))
}
