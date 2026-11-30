//! Nesting: where each flat part goes on its sheets.
//!
//! Parts are packed by their bounding rectangles. They are kept the way they
//! were drawn unless turning some of them a quarter turn saves a sheet, or is
//! the only way a part fits. The same parts always give the same layout. Each
//! new part goes where
//! it fits most tightly into the room left on a sheet (the "maximal
//! rectangles" method, best short side first), biggest parts first, on the
//! earliest sheet that has room.

/// Where one rectangle went.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// Which rectangle, by its place in the list given.
    pub index: usize,
    /// Which sheet, counting from 0.
    pub sheet: usize,
    /// Its lower-left corner on the sheet.
    pub at: [f64; 2],
    /// Whether it was turned a quarter turn, so its width runs up the sheet.
    pub turned: bool,
}

/// What is left of a sheet: rectangles of free room, which may overlap.
#[derive(Debug, Clone, Copy)]
struct Room {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

const EPS: f64 = 1e-9;

/// Whether a rectangle fits a sheet, either way round.
pub fn fits(size: [f64; 2], sheet: [f64; 2]) -> bool {
    let within = |w: f64, h: f64| w <= sheet[0] + EPS && h <= sheet[1] + EPS;
    within(size[0], size[1]) || within(size[1], size[0])
}

/// Pack rectangles onto as few sheets of one size as it can manage. Every
/// rectangle must fit the sheet one way round or the other; one that does
/// not is left out of the answer.
///
/// Rectangles stay as drawn, turning only the ones that fit no other way,
/// unless free quarter turns get everything onto fewer sheets.
pub fn pack(sizes: &[[f64; 2]], sheet: [f64; 2]) -> Vec<Placed> {
    let sheets = |placed: &[Placed]| placed.iter().map(|p| p.sheet + 1).max().unwrap_or(0);
    let as_drawn = pack_with(sizes, sheet, false);
    let turned = pack_with(sizes, sheet, true);
    if sheets(&turned) < sheets(&as_drawn) { turned } else { as_drawn }
}

fn pack_with(sizes: &[[f64; 2]], sheet: [f64; 2], turning: bool) -> Vec<Placed> {
    // Biggest first: by longer side, then by area, then in the order given.
    let mut order: Vec<usize> = (0..sizes.len()).filter(|&i| fits(sizes[i], sheet)).collect();
    // Sizes are compared to the thousandth of a millimeter, so that parts
    // drawn the same size keep their order whatever rounding has done to them.
    let fine = |v: f64| (v * 1000.0).round() as i64;
    let longer = |i: usize| fine(sizes[i][0].max(sizes[i][1]));
    let area = |i: usize| fine(sizes[i][0]) * fine(sizes[i][1]);
    order.sort_by(|&a, &b| longer(b).cmp(&longer(a)).then(area(b).cmp(&area(a))).then(a.cmp(&b)));

    let mut sheets: Vec<Vec<Room>> = Vec::new();
    let mut placed = Vec::with_capacity(order.len());
    for index in order {
        let [w, h] = sizes[index];
        // Which ways round it may go: both, or as drawn if it fits that way, or only turned.
        let fits_drawn = w <= sheet[0] + EPS && h <= sheet[1] + EPS;
        let ways: &[bool] = match (turning, fits_drawn) {
            (true, _) => &[false, true],
            (false, true) => &[false],
            (false, false) => &[true],
        };
        let spot = sheets.iter().enumerate().find_map(|(n, rooms)| best(rooms, w, h, ways).map(|found| (n, found)));
        let (n, (x, y, turned)) = spot.unwrap_or_else(|| {
            sheets.push(vec![Room { x: 0.0, y: 0.0, w: sheet[0], h: sheet[1] }]);
            let found = best(sheets.last().expect("just added"), w, h, ways).expect("it fits an empty sheet");
            (sheets.len() - 1, found)
        });
        let (w, h) = if turned { (h, w) } else { (w, h) };
        take(&mut sheets[n], Room { x, y, w, h });
        placed.push(Placed { index, sheet: n, at: [x, y], turned });
    }
    placed
}

/// The tightest place for a `w` × `h` rectangle in this room, any of the
/// `ways` round it may go: its corner and whether it is turned. Tightest means the least
/// left over along the shorter side of the gap, then the longer; ties go to
/// the lowest, then leftmost, place, and to not turning.
fn best(rooms: &[Room], w: f64, h: f64, ways: &[bool]) -> Option<(f64, f64, bool)> {
    let mut found: Option<([f64; 4], (f64, f64, bool))> = None;
    for room in rooms {
        for &turned in ways {
            let (w, h) = if turned { (h, w) } else { (w, h) };
            if w > room.w + EPS || h > room.h + EPS {
                continue;
            }
            let (spare_w, spare_h) = (room.w - w, room.h - h);
            let score = [spare_w.min(spare_h), spare_w.max(spare_h), room.y, room.x];
            let better = found.as_ref().is_none_or(|(least, _)| {
                // The first score that differs by more than rounding decides.
                score.iter().zip(least).find(|(a, b)| (**a - **b).abs() > EPS).is_some_and(|(a, b)| a < b)
            });
            if better {
                found = Some((score, (room.x, room.y, turned)));
            }
            // A square needs trying only one way.
            if (w - h).abs() <= EPS && !turned {
                break;
            }
        }
    }
    found.map(|(_, place)| place)
}

/// Take a rectangle out of the free room: every room it touches is cut into
/// the strips left around it, and rooms wholly inside another are dropped.
fn take(rooms: &mut Vec<Room>, used: Room) {
    let mut next = Vec::with_capacity(rooms.len() + 4);
    for room in rooms.drain(..) {
        let apart = used.x >= room.x + room.w - EPS
            || used.x + used.w <= room.x + EPS
            || used.y >= room.y + room.h - EPS
            || used.y + used.h <= room.y + EPS;
        if apart {
            next.push(room);
            continue;
        }
        if used.x > room.x + EPS {
            next.push(Room { w: used.x - room.x, ..room });
        }
        if used.x + used.w < room.x + room.w - EPS {
            next.push(Room { x: used.x + used.w, w: room.x + room.w - (used.x + used.w), ..room });
        }
        if used.y > room.y + EPS {
            next.push(Room { h: used.y - room.y, ..room });
        }
        if used.y + used.h < room.y + room.h - EPS {
            next.push(Room { y: used.y + used.h, h: room.y + room.h - (used.y + used.h), ..room });
        }
    }
    let inside = |a: &Room, b: &Room| a.x >= b.x - EPS && a.y >= b.y - EPS && a.x + a.w <= b.x + b.w + EPS && a.y + a.h <= b.y + b.h + EPS;
    for (i, room) in next.iter().enumerate() {
        let covered = next.iter().enumerate().any(|(j, other)| i != j && inside(room, other) && (!inside(other, room) || j < i));
        if !covered {
            rooms.push(*room);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rectangle each placed part covers on its sheet.
    fn covered(sizes: &[[f64; 2]], placed: &[Placed]) -> Vec<(usize, [f64; 2], [f64; 2])> {
        placed
            .iter()
            .map(|p| {
                let [w, h] = sizes[p.index];
                let (w, h) = if p.turned { (h, w) } else { (w, h) };
                (p.sheet, p.at, [p.at[0] + w, p.at[1] + h])
            })
            .collect()
    }

    /// Every rectangle is placed once, on a sheet, clear of every other.
    fn sound(sizes: &[[f64; 2]], sheet: [f64; 2], placed: &[Placed]) {
        let mut seen: Vec<usize> = placed.iter().map(|p| p.index).collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..sizes.len()).collect::<Vec<_>>(), "each placed exactly once");
        let boxes = covered(sizes, placed);
        for (i, (n, lo, hi)) in boxes.iter().enumerate() {
            assert!(lo[0] >= -EPS && lo[1] >= -EPS && hi[0] <= sheet[0] + EPS && hi[1] <= sheet[1] + EPS, "on the sheet");
            for (m, other_lo, other_hi) in &boxes[i + 1..] {
                let apart = n != m || (0..2).any(|k| other_lo[k] >= hi[k] - EPS || lo[k] >= other_hi[k] - EPS);
                assert!(apart, "two rectangles overlap on sheet {n}");
            }
        }
        // No sheet is left empty between used ones.
        let used = placed.iter().map(|p| p.sheet).max().map_or(0, |n| n + 1);
        assert!((0..used).all(|n| placed.iter().any(|p| p.sheet == n)));
    }

    #[test]
    fn rectangles_that_tile_a_sheet_fill_one_sheet() {
        // Six 200 × 200 squares tile a 600 × 400 sheet exactly.
        let sizes = vec![[200.0, 200.0]; 6];
        let placed = pack(&sizes, [600.0, 400.0]);
        sound(&sizes, [600.0, 400.0], &placed);
        assert!(placed.iter().all(|p| p.sheet == 0 && !p.turned));
        // Nothing is turned that fits as well as drawn: one part, or a sheetful.
        assert!(!pack(&[[200.0, 120.0]], [600.0, 400.0])[0].turned);
        let mixed = [[300.0, 200.0], [250.0, 150.0], [120.0, 90.0], [80.0, 200.0]];
        assert!(pack(&mixed, [600.0, 400.0]).iter().all(|p| p.sheet == 0 && !p.turned));
        // A seventh starts a second sheet, in its corner.
        let sizes = vec![[200.0, 200.0]; 7];
        let placed = pack(&sizes, [600.0, 400.0]);
        sound(&sizes, [600.0, 400.0], &placed);
        assert_eq!(placed.iter().filter(|p| p.sheet == 1).map(|p| p.at).collect::<Vec<_>>(), [[0.0, 0.0]]);
    }

    #[test]
    fn a_part_is_turned_when_that_is_the_only_way_or_the_tighter_way() {
        // Taller than the sheet as drawn, it goes in on its side.
        let placed = pack(&[[100.0, 500.0]], [600.0, 400.0]);
        assert_eq!(placed, [Placed { index: 0, sheet: 0, at: [0.0, 0.0], turned: true }]);
        // Two 400 × 300 parts do not fit a 600 × 400 sheet as drawn, side by
        // side or stacked. Turned, they stand side by side and fill it.
        let sizes = [[400.0, 300.0], [400.0, 300.0]];
        let placed = pack(&sizes, [600.0, 400.0]);
        sound(&sizes, [600.0, 400.0], &placed);
        assert!(placed.iter().all(|p| p.sheet == 0 && p.turned));
        // On a sheet a little too narrow for that, they take two.
        assert_eq!(pack(&sizes, [590.0, 400.0]).iter().map(|p| p.sheet).collect::<Vec<_>>(), [0, 1]);
        // What cannot fit either way is left out, and the rest are still placed.
        let sizes = [[700.0, 500.0], [50.0, 50.0]];
        let placed = pack(&sizes, [600.0, 400.0]);
        assert_eq!(placed.iter().map(|p| p.index).collect::<Vec<_>>(), [1]);
        assert!(!fits([700.0, 500.0], [600.0, 400.0]) && fits([400.0, 600.0], [600.0, 400.0]));
    }

    #[test]
    fn the_same_parts_always_give_the_same_layout() {
        let sizes: Vec<[f64; 2]> = (0..40).map(|i| [20.0 + f64::from(i * 37 % 150), 15.0 + f64::from(i * 53 % 110)]).collect();
        let first = pack(&sizes, [600.0, 400.0]);
        assert_eq!(first, pack(&sizes, [600.0, 400.0]));
        sound(&sizes, [600.0, 400.0], &first);
    }

    #[test]
    fn a_sweep_of_mixed_sizes_is_always_sound_and_never_wasteful_beyond_reason() {
        // A small fixed generator, so the sweep is the same on every run.
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = move |most: f64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            1.0 + (seed % 10_000) as f64 / 10_000.0 * (most - 1.0)
        };
        for round in 0..200 {
            let sheet = [200.0 + next(800.0), 150.0 + next(600.0)];
            let count = 1 + (next(60.0) as usize);
            let sizes: Vec<[f64; 2]> = (0..count).map(|_| [next(sheet[0].min(sheet[1]) * 0.9), next(sheet[0].min(sheet[1]) * 0.9)]).collect();
            let placed = pack(&sizes, sheet);
            sound(&sizes, sheet, &placed);
            // Never worse than three times the sheets the parts' area alone would need.
            let area: f64 = sizes.iter().map(|s| s[0] * s[1]).sum();
            let least = (area / (sheet[0] * sheet[1])).ceil().max(1.0) as usize;
            let used = placed.iter().map(|p| p.sheet).max().unwrap() + 1;
            assert!(used <= least * 3, "round {round}: {used} sheets for an area needing {least}");
        }
    }

    #[test]
    fn turning_parts_fits_onto_one_sheet_what_rows_would_spread_over_two() {
        // Three parts whose area is exactly a 400 × 300 sheet. As drawn, no
        // two fit side by side, and stacked they are 400 tall: rows need two
        // sheets. With quarter turns they tile one.
        let sizes = [[300.0, 200.0], [300.0, 100.0], [300.0, 100.0]];
        let placed = pack(&sizes, [400.0, 300.0]);
        sound(&sizes, [400.0, 300.0], &placed);
        assert!(placed.iter().all(|p| p.sheet == 0), "{placed:?}");
        assert!(placed.iter().any(|p| p.turned));
    }
}
