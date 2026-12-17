//! Research (`docs/context/research.md`, ADR 0050): the Academy's scholars, their pace, and every
//! topic, one block each (`TopicSpec`: what each number means). A new topic is its name in `Topic`
//! and its block here; the client's table (`TOPIC_SPECS`) is made from the blocks.

use serde::Serialize;

use super::*;
use crate::time::TICKS_PER_GAME_DAY;
use crate::world::Topic;

/// What a topic needs, costs and gives (`docs/context/research.md`: Topic, Cost of a topic).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopicSpec {
    /// Its name as the game says it: "Mining".
    pub label: &'static str,
    /// What knowing it lets a realm do, in a few words for its card and the wiki.
    pub gives: &'static str,
    /// The topics a realm must know before it can begin this one (`docs/context/research.md`:
    /// Topic tree).
    pub needs: &'static [Topic],
    /// The goods it uses up, carried to the Academy: Food and the goods that fit it. Used up in
    /// step with the work, each its share of the work put in.
    pub goods: Table<f64>,
    /// The scholars' work it takes: one scholar of average Intellect and no Scholarship puts in 1
    /// a tick (`research_work`).
    pub work: f64,
}

impl Topic {
    /// The topic's facts and numbers. Exhaustive: a topic without a block does not compile.
    pub const fn spec(self) -> &'static TopicSpec {
        match self {
            Topic::Mining => &MINING,
        }
    }
}

/// Mining (`docs/context/research.md`: Topics): the first topic, so cheap enough for a starting
/// realm to finish within a few game days with a handful of scholars: four scholars take about a
/// game day and a half; the Food is about what they eat meanwhile, the Wood and Stone a little
/// under a storage's worth of what a starting city gathers in a day. Not exported: in
/// `TOPIC_SPECS`.
const MINING: TopicSpec = TopicSpec {
    label: "Mining",
    gives: "mines: iron ore, gold ore and coal",
    needs: &[],
    goods: Table(&[("food", 20.0), ("wood", 20.0), ("stone", 20.0)]),
    work: 6.0 * TICKS_PER_GAME_DAY,
};

balance! {
/// Most scholars researching at one Academy at a time (`docs/context/research.md`: One topic per
/// Academy): as many as train at a training ground, so a realm needs more Academies, not a bigger
/// one, to research more at once.
pub const ACADEMY_MAX_SCHOLARS: f64 = 6.0;

/// How much faster a point of Scholarship makes a scholar research, as `WORK_SKILL_EFFECT` makes a
/// worker work: full Scholarship (`SKILL_MAX`) doubles their pace (`SCHOLARSHIP_LIMIT`).
pub const SCHOLARSHIP_EFFECT: f64 = WORK_SKILL_EFFECT;

/// The most Scholarship adds to a scholar's pace, as a share of it.
pub const SCHOLARSHIP_LIMIT: f64 = WORK_SKILL_LIMIT;

/// Every topic's facts and numbers, by its name, in the order of `Topic` (`TopicSpec`).
export TOPIC_SPECS = TopicSpecs;
}

/// The topic blocks as the client's table, keyed by name.
struct TopicSpecs;

impl Serialize for TopicSpecs {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(Topic::ALL.len()))?;
        for topic in Topic::ALL {
            map.serialize_entry(topic.name(), topic.spec())?;
        }
        map.end()
    }
}
