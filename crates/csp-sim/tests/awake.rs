//! Every scan of the world's residents, horses, buildings, piles or cities goes through the index
//! of what is awake (`src/awake.rs`, ADR 0049) or says why it reads what rests too (T134.2), so a
//! new step can't make a resting city cost a tick.
//!
//! A scan is any use of one of those lists of a `world` but taking one by its position or id,
//! asking how many there are, or adding one. What may read a list whole:
//! - a scan with a comment `// all: <why>` on its line or up to five lines above it;
//! - a function with that comment right above it, among its doc comments;
//! - a file of [`QUESTIONS`], which says why, but for its steps: a function whose name starts with
//!   one of [`STEPS`] always says it itself;
//! - an invariant (a function that returns `InvariantViolation`s and changes nothing): each tick checks a slice of them
//!   over the whole world (ADR 0004);
//! - the directories of [`WHOLE`];
//! - tests.

use std::path::{Path, PathBuf};

const LISTS: [&str; 5] = ["residents", "horses", "buildings", "piles", "cities"];

/// How the function of a step is named.
const STEPS: [&str; 4] = ["step_", "request_", "resolve_", "run_"];

/// The directories that read the world whole, and why.
const WHOLE: [(&str, &str); 4] = [
    ("invariants/", "they check the whole world, a slice of them each tick (ADR 0004)"),
    ("queries/", "a question about the world as it is, answered for whoever asks"),
    ("admin_map/", "the admin's map shows everything"),
    ("script_bindings/", "a script asks, about what its resident may know"),
];

/// The files whose functions read the lists whole, but for their steps, and why. Mostly they answer
/// a question someone awake asks, or do something once over all it is about.
const QUESTIONS: &[(&[&str], &str)] = &[
    (&["admin_map.rs"], "the admin sees everything"),
    (&["alarms.rs"], "an alarm asks who stands where, once someone attacked, robbed or came in"),
    (&["alliances.rs"], "a change of command or sides reaches everyone it concerns"),
    (
        &["caravans.rs", "caravans/food.rs"],
        "a caravan looks for hands, goods and who threatens it, whoever rests",
    ),
    (&["cities.rs"], "run when a city is founded, changes or ends, over all that is or was its"),
    (
        &[
            "city_layout.rs",
            "hq_growth.rs",
            "mending.rs",
            "npc_acting_first.rs",
            "npc_behaviour.rs",
            "npc_behaviour/run.rs",
            "npc_behaviour/run/breeding.rs",
            "npc_chain.rs",
            "npc_coins.rs",
            "npc_defence.rs",
            "npc_demands.rs",
            "npc_escort.rs",
            "npc_founding.rs",
            "npc_growth.rs",
            "npc_growth/stable_tile.rs",
            "npc_hire.rs",
            "npc_hunts.rs",
            "npc_inner_wall.rs",
            "npc_mending.rs",
            "npc_patrols.rs",
            "npc_plan.rs",
            "npc_posts.rs",
            "npc_repair.rs",
            "npc_retaliate.rs",
            "npc_revive.rs",
            "npc_roads.rs",
            "npc_scores.rs",
            "npc_scouts.rs",
            "npc_stable.rs",
            "npc_stance.rs",
            "npc_stone_walls.rs",
            "npc_supply.rs",
            "npc_take_node.rs",
            "npc_threat.rs",
            "npc_towers.rs",
            "npc_trader.rs",
            "npc_training.rs",
            "temperament.rs",
        ],
        "what an awake city asks of the world while it plans",
    ),
    (&["contracts.rs"], "a contract binds and shows its residents wherever they are"),
    (&["creative.rs"], "a creative action reaches whatever it names"),
    (&["crimes.rs"], "a crime is seen by whoever is there"),
    (&["demands.rs"], "a demand asks what a side knows and holds"),
    (&["directive.rs"], "the admin counts everyone a directive is about"),
    (&["directives.rs"], "the admin picks among every city"),
    (&["drifters.rs"], "a drifter looks for a realm with room, counting all its residents"),
    (&["fixture_ages.rs"], "it ages a fixture, whole"),
    (&["goods_made.rs"], "the tally of all goods in the world, for an invariant"),
    (&["heir/takeover.rs"], "all that was the Leader’s goes to the heir"),
    (&["horse_grant.rs"], "a grant looks for the realm’s stable"),
    (&["hq_fall.rs"], "run when the HQ falls, over all that was its"),
    (&["land_sites.rs", "trade_org.rs"], "world generation"),
    (&["leader.rs"], "a Leader hands over whichever city it is"),
    (&["mirror.rs"], "the client builds its world from all it was sent"),
    (&["names.rs", "renaming.rs"], "a new name differs from every other"),
    (&["new_veins.rs"], "nothing may stand where a new vein comes up"),
    (&["npc_cities.rs"], "world generation, and a new city on the land"),
    (&["orders.rs", "queues.rs"], "an order names its residents"),
    (&["outsiders.rs"], "the areas of all cities, so that whoever moved is found in any"),
    (&["placing.rs"], "nothing is placed where something stands"),
    (&["player_start.rs"], "a new Player’s place among all that stands"),
    (&["running.rs"], "an order looks at whoever shares its carriage"),
    (&["script_params.rs"], "a script’s parameter names one thing of the world"),
    (
        &["siege.rs", "siege/hits.rs"],
        "who and what is at the machine, and whoever had an order on what went",
    ),
    (
        &["sight.rs", "sight/buildings.rs"],
        "who rests still sees and is seen (resting-cities.md: Sight of a resting city)",
    ),
    (
        &["standing.rs"],
        "cities, not what is in them: what one thinks of a former Player fades anyway",
    ),
    (&["starting_city.rs"], "a new city’s place among all that stands"),
    (&["supply_wagons.rs"], "a wagon looks for where to load and whose horse it has"),
    (
        &["survival.rs", "survival/self_managed.rs"],
        "whoever is hungry looks for a storage of theirs, and all that was someone’s who died",
    ),
    (&["trade_org_army.rs"], "the HQ asks who is near and whom it has hired"),
    (&["trade_org_buying.rs"], "an army asks who has Food to sell near it"),
    (
        &["trade_org_punishment.rs"],
        "a punishment asks who stands in its way and what there is to take",
    ),
    (&["trade_org_takes.rs"], "a punishment asks who stands in its way"),
    (&["trade_org_wrecks.rs"], "a punishment asks what a city works and holds"),
    (&["trader_stops.rs"], "a trader asks which cities lie on the way"),
    (&["traders.rs"], "a trader looks for where to go and who is gone"),
    (&["trading_posts.rs"], "a post comes to be, or asks after its own storages"),
    (&["transfers.rs"], "a transfer looks for where to go home to"),
    (&["vein_stands.rs", "veins.rs"], "whoever works a vein, whether their city rests or not"),
    (
        &["walls.rs", "walls/key.rs"],
        "a wall stands for whoever walks by, whether its city rests or not",
    ),
    (&["world_index.rs", "world_index/kept.rs"], "the lookups everyone asks, over what rests too"),
    (&["zeal.rs"], "a realm’s Leader, whether their city rests or not"),
    (&["combat.rs"], "whoever is struck: the city they are of, and who of theirs sees it"),
    (&["offers.rs"], "a side sees whoever is in its Sight"),
];

/// What a use of a list starts with when it doesn't go through the list.
const ONE: [&str; 15] = [
    "[",
    ".push(",
    ".extend(",
    ".len()",
    ".is_empty()",
    ".get(",
    ".get_mut(",
    ".last(",
    ".last_mut(",
    ".as_ptr(",
    ".insert(",
    ".remove(",
    ".swap_remove(",
    ".swap(",
    ".truncate(",
];

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn without_spaces(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// The text with every character that `blank` picks turned into a space, lines kept.
fn blanked(text: &str, from: usize, to: usize) -> String {
    let gone: String =
        text[from..to].chars().map(|c| if c == '\n' { '\n' } else { ' ' }).collect::<String>();
    // Every blanked character is one byte now: pad so that positions in the text stay.
    let pad = " ".repeat(to - from - gone.len());
    format!("{}{gone}{pad}{}", &text[..from], &text[to..])
}

/// The code of a source file: its inline test modules and its comments blanked.
fn code_of(source: &str) -> String {
    let mut code = source.to_string();
    let mut at = 0;
    while let Some(i) = code[at..].find("#[cfg(test)]\nmod ").map(|i| at + i) {
        let line_end = code[i + 13..].find('\n').map_or(code.len(), |n| i + 13 + n);
        at = line_end;
        if code[..line_end].ends_with('{') {
            let end = code[line_end..].find("\n}").map_or(code.len(), |n| line_end + n + 2);
            code = blanked(&code, i, end);
            at = end;
        }
    }
    let mut out = String::with_capacity(code.len());
    for line in code.split_inclusive('\n') {
        match line.find("//") {
            Some(i) => {
                let end = line.trim_end_matches('\n').len();
                out.push_str(&line[..i]);
                out.push_str(&" ".repeat(end - i));
                out.push_str(&line[end..]);
            }
            None => out.push_str(line),
        }
    }
    out
}

/// Whether what follows the list finds one of it by its id, or asks whether one with an id is
/// there: `.iter().find(|r| r.id == id)` and its like, with nothing else asked first.
fn one_by_id(after: &str) -> bool {
    let flat = without_spaces(after.get(..240).unwrap_or(after));
    let Some(rest) = flat.strip_prefix(".iter()").or_else(|| flat.strip_prefix(".iter_mut()"))
    else {
        return false;
    };
    let rest = rest.strip_prefix(".rev()").unwrap_or(rest);
    let Some(rest) = [".find(|", ".position(|", ".any(|"].iter().find_map(|f| rest.strip_prefix(f))
    else {
        return false;
    };
    let Some((name, test)) = rest.split_once('|') else { return false };
    let first = test.split("&&").next().unwrap_or(test);
    let first = first.split(['{', '|']).next().unwrap_or(first);
    first.contains("==") && first.contains(&format!("{}.id", name.trim_start_matches('&')))
}

/// The scans of a file that neither go through the index nor say why, as `line: what`; in a file
/// that `asks`, only those of its steps.
fn unexplained(source: &str, asks: bool) -> Vec<String> {
    let code = code_of(source);
    let lines: Vec<&str> = source.lines().collect();
    let says_why = |line: &str| {
        line.split_once("// all:").is_some_and(|(_, why)| without_spaces(why).len() >= 8)
    };
    let mut out = Vec::new();
    for (i, _) in code.match_indices('.') {
        let name = code[i + 1..].trim_start();
        let Some(list) = LISTS
            .iter()
            .find(|l| name.strip_prefix(**l).is_some_and(|rest| !rest.starts_with(is_ident)))
        else {
            continue;
        };
        let after = name[list.len()..].trim_start();
        if after.starts_with('(') {
            continue;
        }
        let before = code[..i].trim_end();
        let from = before.rfind(|c: char| !is_ident(c)).map_or(0, |n| n + 1);
        let of = &before[from..];
        if !(of.ends_with("world") || matches!(of, "w" | "without")) {
            continue;
        }
        let path = before.rfind(|c: char| !is_ident(c) && c != '.').map_or(0, |n| n + 1);
        let every_position = before[path..].starts_with("0..") || before[..path].ends_with("0..");
        if !every_position && (ONE.iter().any(|o| after.starts_with(o)) || one_by_id(after)) {
            continue;
        }
        // The function it is in: its name, what it returns, and the comments right above it.
        let fn_at = code[..i].rfind("fn ").unwrap_or(0);
        let fn_name: String = code[fn_at + 3..].chars().take_while(|c| is_ident(*c)).collect();
        let signature = &code[fn_at..fn_at + code[fn_at..].find('{').unwrap_or(0)];
        if signature.contains("InvariantViolation") && !signature.contains("&mut WorldState") {
            continue;
        }
        let fn_line = source[..fn_at].matches('\n').count();
        let above_fn = lines[..fn_line]
            .iter()
            .rev()
            .take_while(|l| l.trim_start().starts_with("//") || l.trim_start().starts_with("#["))
            .any(|l| says_why(l));
        let line = source[..i + 1 + (code[i + 1..].len() - name.len())].matches('\n').count();
        let near = lines[(line.saturating_sub(5)).max(fn_line)..=line].iter().any(|l| says_why(l));
        let a_step = STEPS.iter().any(|s| fn_name.starts_with(s));
        if above_fn || near || (asks && !a_step) {
            continue;
        }
        out.push(format!("{}: `{fn_name}`: {}", line + 1, lines[line].trim()));
    }
    out
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
        if entry.is_dir() {
            sources(&entry, out);
        } else if entry.extension().is_some_and(|e| e == "rs") {
            out.push(entry);
        }
    }
}

/// The modules a file declares for tests only (`#[cfg(test)] mod name;`), as paths without `.rs`.
fn test_modules(path: &str, source: &str) -> Vec<String> {
    let base = match path.rsplit_once('/') {
        Some((dir, "mod.rs")) => format!("{dir}/"),
        None if path == "lib.rs" => String::new(),
        _ => format!("{}/", path.trim_end_matches(".rs")),
    };
    let mut out = Vec::new();
    for (i, _) in source.match_indices("#[cfg(test)]\n") {
        let declared = source[i..]
            .lines()
            .skip(1)
            .find(|l| !l.trim_start().starts_with("#["))
            .and_then(|l| l.trim().strip_suffix(';'))
            .and_then(|l| l.rsplit_once("mod "));
        if let Some((_, name)) = declared {
            out.push(format!("{base}{name}"));
        }
    }
    out
}

#[test]
fn a_scan_goes_through_what_is_awake_or_says_why_not() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut paths = Vec::new();
    sources(&root, &mut paths);
    paths.sort();
    let files: Vec<(String, String)> = paths
        .iter()
        .map(|p| {
            let relative = p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
            (relative, std::fs::read_to_string(p).unwrap().replace("\r\n", "\n"))
        })
        .collect();
    let tests: Vec<String> = files.iter().flat_map(|(p, s)| test_modules(p, s)).collect();
    let mut out = Vec::new();
    for (path, source) in &files {
        let module = path.trim_end_matches(".rs");
        let a_test = module.ends_with("_tests")
            || tests.iter().any(|t| module == t || module.starts_with(&format!("{t}/")));
        if a_test || WHOLE.iter().any(|(dir, _)| path.starts_with(dir)) {
            continue;
        }
        let asks = QUESTIONS.iter().any(|(files, _)| files.contains(&path.as_str()));
        out.extend(unexplained(source, asks).into_iter().map(|s| format!("src/{path}:{s}")));
    }
    assert!(
        out.is_empty(),
        "{} scans of the world neither go through `awake` (src/awake.rs) nor say why in a comment \
         `// all: <why>`:\n{}",
        out.len(),
        out.join("\n")
    );
}

#[test]
fn a_new_step_that_scans_the_world_itself_is_found() {
    let step = |body: &str| format!("pub fn step_new(world: &mut WorldState) {{\n{body}\n}}\n");
    for scan in [
        "    for r in &world.residents {}",
        "    for r in &mut world.residents {}",
        "    for i in 0..world.buildings.len() {}",
        "    world\n        .cities\n        .iter()\n        .filter(|c| c.realm_id.is_none());",
        "    world.horses.iter().find(|h| h.x == x && h.id == id);",
        "    world.piles.retain(|p| !p.goods.is_empty());",
        "    let all = &world.residents;",
    ] {
        let source = step(scan);
        assert_eq!(unexplained(&source, false).len(), 1, "{scan}");
        // Also in a file of questions: a step says it itself.
        assert_eq!(unexplained(&source, true).len(), 1);
        assert!(
            unexplained(&step(&format!("    // all: whoever is there\n{scan}")), false).is_empty()
        );
        assert!(unexplained(&format!("// all: whoever is there\n{source}"), false).is_empty());
        assert_eq!(
            unexplained(&step(&format!("    // all:\n{scan}")), false).len(),
            1,
            "no reason"
        );
    }
    for one in [
        "    for r in awake::residents(world) {}",
        "    for i in awake::resident_indices(world) { world.residents[i].order = None; }",
        "    world.residents.iter().find(|r| r.id == id);",
        "    world.cities.iter_mut().find(|c| Some(c.id.as_str()) == id);",
        "    world.residents.push(r);",
    ] {
        assert_eq!(unexplained(&step(one), false), Vec::<String>::new(), "{one}");
    }
}
