use super::*;
use crate::regions::{check_regions, drive_groups, Regions};
use crate::terrain_gen::generate_terrain;

/// A map of Lake with blocks of one terrain drawn on it, each `(x from, x to, y from, y to)`
/// without the last of each.
fn drawn(size: i32, blocks: &[(Terrain, [i32; 4])]) -> TerrainMap {
    let mut map = TerrainMap { size, tiles: vec![Terrain::Lake as u8; (size * size) as usize] };
    for &(terrain, [x0, x1, y0, y1]) in blocks {
        for y in y0..y1 {
            for x in x0..x1 {
                map.tiles[(y * size + x) as usize] = terrain as u8;
            }
        }
    }
    map
}

fn groups(map: &TerrainMap) -> usize {
    drive_groups(map, &|_| true).len()
}

/// The generator's own maps of #1845 (and a small one like it) whose cut-off land has a way out
/// along its region's border.
#[test]
fn joins_land_whose_only_way_out_runs_along_a_border() {
    for (seed, size) in [(57, 128), (76, 2048)] {
        let map = generate_terrain(seed, size);
        let problems = check_regions(&map, &Regions::of(seed, &map));
        assert!(
            problems.iter().all(|p| p.rule != "mainland-drivable"),
            "{seed}-{size}: {problems:?}"
        );
    }
}

/// The map of #1845 with land that has no way out inside its own regions: never made, in silence
/// least of all.
#[test]
#[should_panic(
    expected = "seed 15 at 640 tiles makes no world: a carriage can't reach all of the \
                           mainland. Sea, Lake or a border between regions shuts off 4808 tiles at \
                           (135, 91) in regions {0, 2}"
)]
fn refuses_a_map_with_land_no_way_out_is_found_for() {
    generate_terrain(15, 640);
}

/// Two regions, one above the other, their border between rows 19 and 20. In the upper one a block
/// lies left of the main land, with Lake between them but for the Mountain along the border.
fn parted_but_for_the_border() -> (TerrainMap, Vec<u8>) {
    let map = drawn(
        128,
        &[
            (Terrain::Mountain, [2, 100, 18, 22]),
            (Terrain::Plains, [2, 22, 4, 18]),
            (Terrain::Plains, [40, 100, 4, 18]),
            (Terrain::Lake, [22, 40, 18, 19]),
        ],
    );
    let cells = (0..128 * 128).map(|t| u8::from(t / 128 >= 20)).collect();
    (map, cells)
}

#[test]
fn a_way_along_a_border_leaves_the_range_across_it() {
    let (mut map, cells) = parted_but_for_the_border();
    let before = map.clone();
    assert_eq!(join_for_carriages(&mut map, &cells), []);
    assert_eq!(groups(&map), 1);
    for (t, (was, is)) in before.tiles.iter().zip(&map.tiles).enumerate() {
        assert!(was == is || cells[t] == 0, "cut across the border at {}, {}", t % 128, t / 128);
    }
}

#[test]
fn a_way_that_would_open_a_border_is_not_cut_and_the_land_is_named() {
    // Land a carriage drives on lies right across the border, halfway along the only way out.
    let (mut map, cells) = parted_but_for_the_border();
    map.tiles[20 * 128 + 30] = Terrain::Plains as u8;
    let before = map.clone();
    let cut_off = |tiles, x, y, region| CutOff { tiles, x, y, regions: BTreeSet::from([region]) };
    assert_eq!(
        join_for_carriages(&mut map, &cells),
        [cut_off(20 * 14, 2, 4, 0), cut_off(1, 30, 20, 1)]
    );
    assert_eq!(map, before);
}

/// The first block's way out leads through the second, which is joined only because the way out of
/// a smaller one runs through it: the first must be tried again after that.
#[test]
fn a_group_is_tried_again_once_the_one_before_it_is_joined_by_anothers_way() {
    // Left to right: the first block, the second (over the border at 47), the third (over the
    // border at 73) and the main land; below the second, a fourth.
    let mut map = drawn(
        128,
        &[
            (Terrain::Mountain, [2, 126, 10, 30]),
            (Terrain::Plains, [2, 32, 10, 30]),
            (Terrain::Plains, [35, 60, 10, 30]),
            (Terrain::Plains, [63, 83, 10, 30]),
            (Terrain::Plains, [86, 126, 10, 40]),
            (Terrain::Mountain, [48, 58, 30, 33]),
            (Terrain::Plains, [48, 58, 33, 63]),
        ],
    );
    let region = |x: usize| if x < 47 { 0 } else { 1 + u8::from(x >= 73) };
    let cells: Vec<u8> = (0..128 * 128).map(|t| region(t % 128)).collect();
    assert_eq!(groups(&map), 5);
    assert_eq!(join_for_carriages(&mut map, &cells), []);
    assert_eq!(groups(&map), 1);
}
