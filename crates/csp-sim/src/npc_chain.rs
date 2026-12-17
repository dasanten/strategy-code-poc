//! The chain an NPC city's reserve drives (`CONTEXT.md`: NPC city, NPC reserve): which goods it is
//! short of, most first, and which workplace makes each. Its planning pass sends spare hands to
//! the workplace of the good shortest (`plan_city`) and picks the next workplace to build from the
//! same list (`next_project`). The Trade Organization's cities run the same chain for their
//! warehouses, whose stock floor is their reserve. Queries only: nothing moves.

use csp_shared::balance::{MAP_SIZE, NPC_SURPLUS_CAP, NPC_SURPLUS_PAST_CAP};
use csp_shared::world::{Building, BuildingKind, City, CityProject, Good, Stock, WorldState};

use crate::npc_coins::earns_coins;
use crate::queries::building::{
    build_materials_of, building_at, has_choice, is_stone, materials_needed, max_workers,
    recipe_for, recipe_input, wooden_wall_index_at, workplace_good,
};
use crate::queries::city::for_sale;
use crate::queries::names::{good_name, held, held_in};
use crate::queries::npc_trade::{
    npc_city_good_stock, npc_city_stock, npc_makes_steel, npc_needs_scale, npc_reserve,
    npc_smithy_good, NPC_SMITHY_WEAPON,
};
use crate::queries::warehouse::{stock_floor, warehouse_keeps};
use crate::world_index::{building_index, buildings_of_city, city_buildings, city_by_id};

/// The workplace that processes goods into one the chain wants, by that good (`PROCESSED_BY`):
/// for a city that goes for Steel (`npc_makes_steel`) also Steel at a smelter and the steel kit
/// at a smithy; for an NPC city also Tools at a smithy.
pub fn processed_by(world: &WorldState, city: &City, good: Good) -> Option<BuildingKind> {
    match good {
        Good::Iron => Some(BuildingKind::Smelter),
        Good::Coins => Some(BuildingKind::Mint),
        g if g == NPC_SMITHY_WEAPON => Some(BuildingKind::Smithy),
        // An NPC city forges its Tools (`CONTEXT.md`: Tools); the Trade Organization's warehouses
        // get them as any good.
        Good::Tools if city.trade_org.is_none() => Some(BuildingKind::Smithy),
        Good::Steel if npc_makes_steel(world, city) => Some(BuildingKind::Smelter),
        Good::Bow | Good::Arrows if for_sale(city) => Some(BuildingKind::Smithy),
        Good::SteelSword | Good::SteelArmour | Good::SteelShield
            if npc_makes_steel(world, city) =>
        {
            Some(BuildingKind::Smithy)
        }
        Good::Food
        | Good::Wood
        | Good::Stone
        | Good::IronOre
        | Good::GoldOre
        | Good::Spear
        | Good::Sword
        | Good::Shield
        | Good::Armour
        | Good::Coal
        | Good::Steel
        | Good::SteelSword
        | Good::SteelShield
        | Good::SteelArmour
        | Good::Tools
        | Good::Bow
        | Good::Crossbow
        | Good::Arrows
        | Good::Book(_) => None,
    }
}

/// What one batch at the workplace that makes `good` uses up, when a workplace processes it
/// (`chainInput`): 2 Iron ore for Iron, Iron and Wood for a spear, Iron and Coal for Steel. `None`
/// for a good dug, cut or farmed.
pub fn chain_input(world: &WorldState, city: &City, good: Good) -> Option<Stock> {
    let kind = processed_by(world, city, good)?;
    recipe_for(kind, Some(good_name(good))).map(|r| recipe_input(r).into_iter().collect())
}

/// The city a workplace works for (`workplaceCity`): its own by `cityId`, or the one with it among
/// its `workplaceIds`.
fn workplace_city<'w>(world: &'w WorldState, b: &Building) -> Option<&'w City> {
    match &b.city_id {
        Some(id) => city_by_id(world, id),
        None => world.cities.iter().find(|c| c.workplace_ids.iter().flatten().any(|w| *w == b.id)),
    }
}

/// What a workplace makes for an NPC city (`chainGood`): its good (`workplace_good`); a smithy,
/// what its city forges (`npc_smithy_good`). Of the smelters of a city that goes for Steel, every
/// second one in the order they stand smelts Steel, the others Iron.
pub fn chain_good(world: &WorldState, b: &Building) -> Option<Good> {
    match b.kind {
        BuildingKind::Smithy => {
            Some(workplace_city(world, b).map_or(NPC_SMITHY_WEAPON, |c| npc_smithy_good(world, c)))
        }
        BuildingKind::Smelter => {
            let Some(city) = workplace_city(world, b) else { return Some(Good::Iron) };
            let smelters: Vec<&Building> = own_workplaces(world, city)
                .into_iter()
                .filter(|w| w.kind == BuildingKind::Smelter)
                .collect();
            let nth = smelters.iter().position(|w| w.id == b.id).unwrap_or(0);
            Some(if nth % 2 == 1 && npc_makes_steel(world, city) {
                Good::Steel
            } else {
                Good::Iron
            })
        }
        BuildingKind::TownHall
        | BuildingKind::House
        | BuildingKind::Storage
        | BuildingKind::Warehouse
        | BuildingKind::Wall
        | BuildingKind::Gate
        | BuildingKind::Tower
        | BuildingKind::Farm
        | BuildingKind::Stable
        | BuildingKind::Mine
        | BuildingKind::Quarry
        | BuildingKind::LumberCamp
        | BuildingKind::Mint
        | BuildingKind::TrainingGround
        | BuildingKind::Road
        | BuildingKind::Carriage
        | BuildingKind::Haven
        | BuildingKind::Boat
        | BuildingKind::Ship
        | BuildingKind::Ram
        | BuildingKind::Catapult
        | BuildingKind::Academy => workplace_good(world, b, None),
    }
}

/// What a worker at one of a city's workplaces is told to make (`chainMakes`): its chain good
/// where the workplace has a choice (`has_choice`), else nothing.
pub fn chain_makes(world: &WorldState, b: &Building) -> Option<Good> {
    if has_choice(b.kind) {
        chain_good(world, b)
    } else {
        None
    }
}

/// Where in `world.buildings` the city's own workplaces stand, finished or begun
/// (`ownWorkplaces`): its farms (and other buildings of its by `cityId`) and those in its
/// `workplaceIds`.
pub fn own_workplace_indices(world: &WorldState, city: &City) -> Vec<usize> {
    // Its own by `cityId`, then those it works by id, in the world's order as one scan gives them.
    let mut own: Vec<usize> = buildings_of_city(world, &city.id).map(|(i, _)| i).collect();
    own.extend(city.workplace_ids.iter().flatten().filter_map(|id| building_index(world, id)));
    own.retain(|&i| max_workers(world.buildings[i].kind).is_some());
    own.sort_unstable();
    own.dedup();
    own
}

/// The city's own workplaces, finished or begun (`ownWorkplaces`), but for one begun on a node it
/// gave up (`gave_up_site`): nothing comes of that.
pub fn own_workplaces<'w>(world: &'w WorldState, city: &City) -> Vec<&'w Building> {
    own_workplace_indices(world, city)
        .into_iter()
        .map(|i| &world.buildings[i])
        .filter(|b| !crate::npc_scouts::gave_up_site(world, city, b))
        .collect()
}

/// Whether one of the city's workplaces, finished or not, makes a good (`makes`). A smithy forges
/// every piece of its city's kit in turn (`npc_smithy_good`), so it makes each of them.
pub fn makes(world: &WorldState, city: &City, good: Good) -> bool {
    let own = own_workplaces(world, city);
    if processed_by(world, city, good) == Some(BuildingKind::Smithy)
        && own.iter().any(|b| b.kind == BuildingKind::Smithy)
    {
        return true;
    }
    own.iter().any(|b| chain_good(world, b) == Some(good))
}

/// Whether a stock holds the goods of one batch (`holdsBatch`).
pub fn holds_batch(stock: Option<&Stock>, input: &Stock) -> bool {
    input.iter().all(|(g, n)| held_in(stock, *g) >= *n)
}

/// A good a city is short of, and how much of what it wants of it it lacks, 0 to 1 (`Shortage`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shortage {
    pub good: Good,
    pub share: f64,
}

/// What an NPC city lacks of its reserve, the shortest first (`reserveLacks`): what its storages
/// lack of it (`npc_reserve`; a Trade Org city, what its warehouses lack of their stock floor,
/// `trade_org_reserve`), and of the materials its `project` still needs beyond that, as a share of
/// what it wants of each. Ties go by the reserve's order.
pub fn reserve_lacks(
    world: &WorldState,
    city: &City,
    project: Option<&CityProject>,
) -> Vec<Shortage> {
    let mut want = if city.trade_org.is_some() {
        trade_org_reserve(world, city)
    } else {
        npc_reserve(world, city)
    };
    // A town's upgrade to stone takes only Stone beyond its reserve (`CONTEXT.md`: Wood or stone):
    // it makes the city short of nothing, so its hands go on working for what else it wants.
    let upgrade = matches!(
        project,
        Some(CityProject::Build { building, material, .. }) if is_stone(*building, *material)
    );
    if !upgrade {
        for (good, n) in project_needs(world, project) {
            *want.entry(good).or_insert(0.0) += n;
        }
    }
    // Nor is the Stone a town sets aside for its wall ever short (Epic 113): its roads, repairs
    // and trade leave it, but its walls spending it don't pull its hands off other work; they
    // refill it working for surplus. (A big city upgrading its wall kept its whole crew at the
    // quarry, off its new mine.)
    if city.trade_org.is_none() {
        let aside = crate::npc_stone_walls::wall_stone_set_aside(world, city);
        if let Some(stone) = want.get_mut(&Good::Stone).filter(|_| aside > 0.0) {
            *stone = (*stone - aside).max(0.0);
        }
    }
    let stock = if city.trade_org.is_some() {
        warehouse_stock(world, city)
    } else {
        npc_city_good_stock(world, city)
    };
    let mut out: Vec<Shortage> = want
        .iter()
        .map(|(good, n)| Shortage {
            good: *good,
            share: if *n > 0.0 { (n - held(&stock, *good)) / n } else { 0.0 },
        })
        .filter(|s| s.share > 1e-9)
        .collect();
    out.sort_by(|a, b| b.share.total_cmp(&a.share));
    out
}

/// What an NPC city is short of, the shortest first (`shortages`, `CONTEXT.md`: NPC reserve): what
/// it lacks of its reserve and its project (`reserve_lacks`), Coins only for a city that can earn
/// them (`earns_coins`). `size` is the map's.
pub fn shortages(
    world: &WorldState,
    city: &City,
    size: i32,
    project: Option<&CityProject>,
) -> Vec<Shortage> {
    // Tools are never short: spare hands forge them as surplus work (`NPC_SURPLUS_CAP`,
    // `CONTEXT.md`: Tools).
    let short: Vec<Shortage> =
        reserve_lacks(world, city, project).into_iter().filter(|s| s.good != Good::Tools).collect();
    // Looked into only once Coins are short: finding a way to earn them looks over the map.
    if city.trade_org.is_some()
        || !short.iter().any(|s| s.good == Good::Coins)
        || earns_coins(world, city, size)
    {
        return short;
    }
    short.into_iter().filter(|s| s.good != Good::Coins).collect()
}

/// The goods an NPC city is short of, the shortest first (`shortGoods`).
pub fn short_goods(
    world: &WorldState,
    city: &City,
    size: i32,
    project: Option<&CityProject>,
) -> Vec<Good> {
    shortages(world, city, size, project).into_iter().map(|s| s.good).collect()
}

/// How many times its `NPC_SURPLUS_CAP` an NPC city works for surplus up to (`surplusSteps`): one
/// for each step of its needs, less under Trade (`NPC_STANCE.trade_surplus_cap`, `CONTEXT.md`:
/// Stance), so more goes to market.
pub fn surplus_steps(world: &WorldState, city: &City) -> f64 {
    npc_needs_scale(world, city) * crate::npc_stance::surplus_cap_factor(city)
}

/// How an NPC city weighs its workplaces for surplus work (`surplusWork`, `CONTEXT.md`: Spare
/// hands' work), from what it holds now: for a workplace, how full its good's cap is
/// (`NPC_SURPLUS_CAP` for each step of its needs, past the reserve), below 1 and lowest for the
/// good that wants hands most. `None` for one not to be worked for surplus: its good at its cap or
/// with no cap, or a workplace that processes goods while `storage` holds a batch of its input
/// only by eating into the reserve.
pub struct SurplusWork {
    city_id: String,
    stock: Stock,
    reserve: Stock,
    steps: f64,
    spare: Stock,
}

impl SurplusWork {
    /// Worked out from what the city holds now (`surplusWork(world, city, storage)`).
    pub fn of(world: &WorldState, city: &City, storage: Option<&Building>) -> Self {
        let stock = npc_city_stock(world, city);
        let reserve = npc_reserve(world, city);
        let steps = surplus_steps(world, city);
        let mut spare = Stock::new();
        for (good, n) in storage.and_then(|s| s.stock.as_ref()).into_iter().flatten() {
            spare.insert(*good, n - held(&reserve, *good));
        }
        SurplusWork { city_id: city.id.clone(), stock, reserve, steps, spare }
    }

    /// How full a workplace's good's cap is, if it is to be worked for surplus.
    pub fn full(&self, world: &WorldState, place: &Building) -> Option<f64> {
        let good = chain_good(world, place)?;
        let cap = NPC_SURPLUS_CAP.get(good_name(good)).filter(|c| *c != 0.0)?;
        let city = city_by_id(world, &self.city_id[..])?;
        if let Some(input) = chain_input(world, city, good) {
            if !holds_batch(Some(&self.spare), &input) {
                return None;
            }
        }
        let full = (held(&self.stock, good) - held(&self.reserve, good)) / (cap * self.steps);
        (full < 1.0).then_some(full)
    }

    /// How full a workplace's good's cap is once it is at its cap, if it is to be worked past it
    /// (`CONTEXT.md`: Spare hands' work): from 1 up to `NPC_SURPLUS_PAST_CAP`; never a farm.
    pub fn past(&self, world: &WorldState, place: &Building) -> Option<f64> {
        if place.kind == BuildingKind::Farm {
            return None;
        }
        let good = chain_good(world, place)?;
        let cap = NPC_SURPLUS_CAP.get(good_name(good)).filter(|c| *c != 0.0)?;
        let city = city_by_id(world, &self.city_id[..])?;
        if let Some(input) = chain_input(world, city, good) {
            if !holds_batch(Some(&self.spare), &input) {
                return None;
            }
        }
        let full = (held(&self.stock, good) - held(&self.reserve, good)) / (cap * self.steps);
        (1.0..NPC_SURPLUS_PAST_CAP).contains(&full).then_some(full)
    }
}

/// The materials a project still needs (`projectNeeds`): its site's, or all of the building's
/// before it is laid out.
pub fn project_needs(world: &WorldState, project: Option<&CityProject>) -> Stock {
    let Some(CityProject::Build { building, x, y, material }) = project else {
        return Stock::new();
    };
    if let Some(site) = crate::npc_growth::project_site(world, *building, *material, *x, *y) {
        return materials_needed(site);
    }
    // A stone wall or gate over a wooden one still takes all its Stone (`CONTEXT.md`: Wood or
    // stone).
    let upgrade = is_stone(*building, *material)
        && wooden_wall_index_at(world, *x as i32, *y as i32, *building).is_some();
    // The TypeScript's `buildingAt` without a size: `MAP_SIZE`.
    match building_at(world, *x as i32, *y as i32, MAP_SIZE) {
        Some(_) if !upgrade => Stock::new(),
        _ => build_materials_of(*building, *material),
    }
}

/// A Trade Org city's finished warehouses (`tradeOrgWarehouses`); none for any other city.
pub fn trade_org_warehouses<'w>(world: &'w WorldState, city: &City) -> Vec<&'w Building> {
    if city.trade_org.is_none() {
        return Vec::new();
    }
    city_buildings(world, &city.id)
        .filter(|b| b.kind == BuildingKind::Warehouse && b.site.is_none())
        .collect()
}

/// The reserve of a Trade Org city (`tradeOrgReserve`): the stock floor of its warehouses, Food
/// aside.
pub fn trade_org_reserve(world: &WorldState, city: &City) -> Stock {
    let mut reserve = Stock::new();
    for b in trade_org_warehouses(world, city) {
        for (good, n) in stock_floor(world, b) {
            if good != Good::Food {
                *reserve.entry(good).or_insert(0.0) += n;
            }
        }
    }
    reserve
}

/// What a Trade Org city's warehouses hold together (`warehouseStock`).
pub fn warehouse_stock(world: &WorldState, city: &City) -> Stock {
    let mut sum = Stock::new();
    for b in trade_org_warehouses(world, city) {
        for (good, n) in b.stock.iter().flatten() {
            *sum.entry(*good).or_insert(0.0) += n;
        }
    }
    sum
}

/// Where a city keeps what its chain makes and uses up (`chainStore`): an NPC city its storage; a
/// Trade Org city its warehouse of goods, at the HQ the one that is not its coin warehouse.
pub fn chain_store<'w>(world: &'w WorldState, city: &City) -> Option<&'w Building> {
    if city.trade_org.is_some() {
        return trade_org_warehouses(world, city)
            .into_iter()
            .find(|b| warehouse_keeps(world, b).iter().any(|g| *g != Good::Coins));
    }
    city_buildings(world, &city.id).find(|b| b.kind == BuildingKind::Storage && b.site.is_none())
}

/// Where in `world.buildings` the city's chain store stands (`chainStore`).
pub fn chain_store_index(world: &WorldState, city: &City) -> Option<usize> {
    let store = chain_store(world, city)?;
    building_index(world, &store.id)
}

/// The warehouse a Trade Org city's worker stores a load of `goods` in (`warehouseFor`): the
/// first that keeps one of them, Food aside. None for a load of Food, and none for any other city.
pub fn warehouse_for<'w>(
    world: &'w WorldState,
    city: &City,
    goods: &[Good],
) -> Option<&'w Building> {
    let kept: Vec<Good> = goods.iter().copied().filter(|g| *g != Good::Food).collect();
    if kept.is_empty() {
        return None;
    }
    trade_org_warehouses(world, city)
        .into_iter()
        .find(|b| warehouse_keeps(world, b).iter().any(|g| kept.contains(g)))
}

/// Invariant `steel-only-with-coal` (`CONTEXT.md`: NPC reserve; ADR 0004): an NPC city keeps Steel,
/// Coal and the steel kit in its reserve only while it knows of a coal node (`npc_makes_steel`), and
/// then keeps no spear.
pub fn steel_only_with_coal(world: &WorldState) -> Vec<crate::sight::InvariantViolation> {
    let steel = [Good::Steel, Good::Coal, Good::SteelSword, Good::SteelArmour, Good::SteelShield];
    let mut out = Vec::new();
    for city in world.cities.iter().filter(|c| c.realm_id.is_none() && c.trade_org.is_none()) {
        let reserve = npc_reserve(world, city);
        let keeps = |g: &Good| held(&reserve, *g) > 0.0;
        let makes_steel = npc_makes_steel(world, city);
        let wrong = if makes_steel {
            keeps(&NPC_SMITHY_WEAPON).then(|| "goes for Steel but keeps spears".to_string())
        } else {
            steel.iter().find(|g| keeps(g)).map(|g| {
                format!("knows of no coal node but keeps {} in its reserve", good_name(*g))
            })
        };
        if let Some(message) = wrong {
            out.push(crate::sight::InvariantViolation {
                invariant: "steel-only-with-coal".into(),
                message: format!("{} {message}", city.id),
                entity_ids: vec![city.id.clone()],
            });
        }
    }
    out
}

#[cfg(test)]
mod tests;
