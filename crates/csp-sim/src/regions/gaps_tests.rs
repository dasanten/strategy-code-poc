use super::*;
use crate::regions::{check_regions, RegionKind, Regions, NONE};
use crate::terrain_gen::generate_terrain;
use csp_shared::terrain::Terrain;

/// #1851: each of these had a way too narrow: two gaps side by side where the border bends, short
/// borders by a corner of regions (36, 116, 182) and a speck of one region inside another (209).
#[test]
fn every_way_is_as_wide_as_a_way_must_be_where_borders_bend_or_are_short() {
    for (seed, size) in [(285, 640), (36, 1024), (116, 1024), (182, 1024), (209, 1024)] {
        let map = generate_terrain(seed, size);
        assert_eq!(check_regions(&map, &Regions::of(seed, &map)), [], "{seed}-{size}");
    }
}

/// The gap opened on the border between region 1, where `one` says, and region 0, on a piece of
/// land 40 tiles across in a map of 1,024.
fn gap_on(one: impl Fn(i32, i32) -> bool) -> Option<BTreeSet<usize>> {
    let size = 1024;
    let land = 500..540;
    let cell = |x: i32, y: i32| match land.contains(&x) && land.contains(&y) {
        true => u8::from(one(x, y)),
        false => NONE,
    };
    let cells: Vec<u8> = (0..size * size).map(|t| cell(t % size, t / size)).collect();
    let parted = |t: usize, nb: usize| cells[nb] != NONE && cells[nb] != cells[t];
    let border: Vec<usize> = (0..cells.len())
        .filter(|&t| cells[t] != NONE && neighbours(size, t).iter().any(|&nb| parted(t, nb)))
        .collect();
    let stretches = stretches_of(size, &border);
    assert_eq!(stretches.len(), 1);
    let radius = f64::from(pass_width(size)) / 2.0 + 0.5;
    open_gap(size, &cells, &stretches[0], 0.5, 4.0, radius, |_| false)
}

#[test]
fn a_gap_is_opened_on_a_straight_border_and_none_round_a_speck() {
    let gap = gap_on(|x, _| x >= 520).expect("a straight border has room");
    assert!(span(1024, &gap.into_iter().collect::<Vec<_>>()) >= 8);
    // Four tiles by four: 28 border tiles, as many as on a long enough border, but 6 tiles across.
    assert_eq!(gap_on(|x, y| (520..524).contains(&x) && (520..524).contains(&y)), None);
}

/// A way most of which is filled again: the last look before a map is handed out.
#[test]
#[should_panic(expected = "makes no world: the way at")]
fn refuses_a_map_with_a_way_too_narrow() {
    let (seed, size) = (1, 1024);
    let mut map = generate_terrain(seed, size);
    let regions = Regions::of(seed, &map);
    let cells: Vec<u8> = (0..map.tiles.len())
        .map(|t| match regions.id_of_tile(t) {
            Some(id) if regions.regions[id as usize].kind != RegionKind::Island => id as u8,
            _ => NONE,
        })
        .collect();
    let layout = Layout::new(seed, size);
    refuse_narrow_ways(&map, &layout, &cells); // Sound as generated.
    let way = &regions.ways[0];
    for &t in &way.tiles {
        let (x, y) = (t as i32 % size, t as i32 / size);
        if (x - way.x).abs().max((y - way.y).abs()) > 1 {
            map.tiles[t] = Terrain::Mountain as u8;
        }
    }
    refuse_narrow_ways(&map, &layout, &cells);
}
