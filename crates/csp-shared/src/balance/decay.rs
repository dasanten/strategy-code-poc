//! Teardown, decay, repair and ruins.

use super::*;
use crate::building_spec::spec_table;

use super::clock::real_days;

balance! {
/// Tearing down takes less work than building (`CONTEXT.md`: Tearing down): this share of the
/// building's `BUILD_WORK`, or of the work put into an unfinished site so far.
pub const TEARDOWN_WORK_SHARE: f64 = 0.5;

/// Share of a finished building's materials left in its pile when it is torn down, rounded down
/// to whole units. An unfinished site leaves all its delivered materials.
pub const TEARDOWN_MATERIALS_RETURNED: f64 = 0.5;

/// Game days a finished building of each kind takes to lose all its condition, unrepaired
/// (`CONTEXT.md`: Decay): it loses an even share each game day, used or not. Counted to keep its
/// real length however fast the game clock: a city left alone for a real month is still there: its buildings may be worn, but none has fallen to
/// ruin from decay alone (Daniel, 2026-11-17). Decay only: Food and defence while away are the
/// Player's own scripts. Roads and the wooden walls and gates go fastest, in 45 real days; farms
/// in 60; timber buildings and towers in 75; storages, workplaces on a node, training grounds and
/// havens in 90; the town hall in 120; those mostly of stone (warehouse, smelter, mint,
/// smithy) in 180. A kind not listed (a carriage, boat or ship site) never decays.
pub const DECAY_DAYS: Table<f64> = spec_table!(f64, |s| s.decay_days);

/// Share of its condition lost from which a building reads worn, rather than good
/// (`CONTEXT.md`: Decay), and can be repaired: a road after about eleven real days.
pub const DECAY_WORN: f64 = 0.25;

/// Share of its condition lost from which a building reads nearly a ruin.
pub const DECAY_NEARLY_RUIN: f64 = 0.75;

/// Share of a building's materials a repair takes (`CONTEXT.md`: Repairing), rounded up to whole
/// units of each good: a tile of road or wall a unit, a house 5 Wood.
pub const REPAIR_MATERIALS_SHARE: f64 = 0.25;

/// Share of a building's `BUILD_WORK` a repair takes: less than building it, and less than
/// tearing it down (`TEARDOWN_WORK_SHARE`).
pub const REPAIR_WORK_SHARE: f64 = 0.25;

/// Game days a ruin stands before it collapses (`CONTEXT.md`: Ruin): "a long while more", a real
/// month (Daniel, 2026-11-17), time enough to notice it and rebuild it.
pub const RUIN_COLLAPSE_DAYS: f64 = real_days(1800.0);

/// Share of a building's materials rebuilding its ruin takes (`CONTEXT.md`: Ruin), rounded up to
/// whole units: more than a repair, less than a new one.
pub const REBUILD_MATERIALS_SHARE: f64 = 0.5;

/// Share of a building's `BUILD_WORK` rebuilding its ruin takes: more than a repair, less than
/// building it new.
pub const REBUILD_WORK_SHARE: f64 = 0.5;

/// Share of a building's materials that lies on its tiles once its ruin collapses, rounded down
/// to whole units, as when it is torn down (`TEARDOWN_MATERIALS_RETURNED`).
pub const COLLAPSE_MATERIALS_LEFT: f64 = 0.25;
}
