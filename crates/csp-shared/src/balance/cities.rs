//! A city's area and distances, and how far a resident sees.

balance! {
/// Starting cities lie at least this many tiles apart (over half an hour's walk on plains), when the
/// map has room; otherwise as far apart as it allows.
pub const CITY_MIN_DISTANCE: f64 = 1200.0;

/// How near a city building must stand to the city's town hall, or to another building already
/// part of that city, to be part of it too (`CONTEXT.md`: City building), in tiles along each
/// direction from footprint to footprint. A wall with gaps of up to eleven tiles still holds
/// together.
pub const CITY_BUILDING_REACH: f64 = 12.0;

/// How far around each of its buildings' footprints a city's area reaches (`CONTEXT.md`: City
/// area), in tiles along each direction: about the old 40 m tile right next to them.
pub const CITY_AREA_MARGIN: f64 = 4.0;

/// How far beyond a city's area its workplaces are still in its reach (`CONTEXT.md`: Reach), in
/// tiles along each direction: a short walk, about 12 minutes on plains, as far as the nearest
/// Hills and Forest mostly lie. A workplace further out is the land's, and whoever works it a
/// traveller.
pub const CITY_REACH_WALK: f64 = 96.0;

/// How far beyond a resting city's reach a traveller wakes it (`CONTEXT.md`: Waking), in tiles along
/// each direction: as far as a resident sees (`SIGHT_RANGE`), so nobody near sees a city that stands
/// still, and further than anything is shot or thrown.
pub const REST_WAKE_MARGIN: f64 = SIGHT_RANGE;

/// Most game days a city rests on one measured day (`CONTEXT.md`: Resting city): then it is played
/// for a day and measured again, so what one day can't tell of the next never adds up for long.
pub const REST_DAYS_MAX: f64 = 10.0;

/// Most of an NPC city's hands, as a share, that may do another job at the end of its measured
/// day than at its start (`CONTEXT.md`: Measured day): past it the city was turning to other work,
/// and the day shows nothing of the next.
pub const REST_HANDS_MOVED: f64 = 0.1;

/// Most tiles a ring of walls and gates can shut in (`CONTEXT.md`: Walls in combat): ground cut
/// off by walls from more than this, a square of 400 tiles along each side, counts as outside.
pub const WALL_ENCLOSES_MAX: f64 = 160_000.0;

/// How far a resident sees, in tiles (`CONTEXT.md`: Sight).
pub const SIGHT_RANGE: f64 = 48.0;

/// How often each realm's Last seen is brought up to date, in ticks (`CONTEXT.md`: Last seen).
/// Realms are staggered by their id, so about one in this many refreshes on a tick; a building
/// that leaves sight between two refreshes is remembered as it was up to this many ticks earlier.
pub const LAST_SEEN_EVERY_TICKS: f64 = 5.0;
}
