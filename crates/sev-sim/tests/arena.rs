use glam::{vec2, Vec2};
use sev_sim::arena::{Arena, Axis, ARENA_JSON};
use sev_sim::geom::is_free;
use sev_sim::nav::{Field, Grid};
use sev_sim::tune::{RADIUS_BODY, SAMURAI_RADIUS};
use sev_sim::{Place, MAX_PLAYERS, MAX_STALLS};

#[test]
fn parses_and_everything_is_reachable() {
    let a: Arena = serde_json::from_str(ARENA_JSON).unwrap();
    let grid = Grid::new(&a);
    let mut points: Vec<_> = a.player_starts.clone();
    points.extend(a.spawns.iter().map(|s| s.pos));
    for p in &a.passages {
        let mid = (p.min + p.max) * 0.5;
        match p.axis {
            Axis::X => points.extend([vec2(p.min.x, mid.y), vec2(p.max.x, mid.y)]),
            Axis::Z => points.extend([vec2(mid.x, p.min.y), vec2(mid.x, p.max.y)]),
        }
    }
    let mut field = Field::default();
    for &from in &points {
        assert!(grid.walkable(from), "{from} is solid");
        grid.flood(from, &mut field);
        for &to in &points {
            assert!(grid.reachable(&field, to), "{to} cannot be reached from {from}");
        }
    }
}

#[test]
fn every_place_parses_and_everything_in_it_is_reachable() {
    for place in Place::ALL {
        let a = Arena::of(place);
        assert_eq!(a.player_starts.len(), MAX_PLAYERS, "{place:?}");
        assert!(a.stalls.len() <= MAX_STALLS, "{place:?}");
        // Nobody starts or comes in inside anything solid.
        let clear = |p: Vec2, r: f32| is_free(a, p, r) && a.barriers.iter().all(|b| p.distance(p.clamp(b.min, b.max)) >= r);
        for &p in &a.player_starts {
            assert!(clear(p, SAMURAI_RADIUS), "{place:?}: start {p} is in something");
        }
        for g in &a.spawns {
            assert!(clear(g.pos, RADIUS_BODY), "{place:?}: gate {} is in something", g.id);
        }
        let mut points: Vec<Vec2> = a.player_starts.iter().copied().chain(a.spawns.iter().map(|s| s.pos)).collect();
        for p in &a.passages {
            let mid = (p.min + p.max) * 0.5;
            match p.axis {
                Axis::X => points.extend([vec2(p.min.x, mid.y), vec2(p.max.x, mid.y)]),
                Axis::Z => points.extend([vec2(mid.x, p.min.y), vec2(mid.x, p.max.y)]),
            }
        }
        // Each passage can be walked into and out of: there is room for a samurai just beyond both ends.
        for p in &a.passages {
            let (mid, half) = ((p.min + p.max) * 0.5, (p.max - p.min) * 0.5);
            let out = match p.axis {
                Axis::X => vec2(half.x + SAMURAI_RADIUS, 0.0),
                Axis::Z => vec2(0.0, half.y + SAMURAI_RADIUS),
            };
            for end in [mid - out, mid + out] {
                assert!(is_free(a, end, SAMURAI_RADIUS), "{place:?}: no way into {} at {end}", p.id);
            }
        }
        let grid = Grid::new(a);
        let mut field = Field::default();
        for &from in &points {
            assert!(grid.walkable(from), "{place:?}: {from} is solid");
            grid.flood(from, &mut field);
            for &to in &points {
                assert!(grid.reachable(&field, to), "{place:?}: {to} cannot be reached from {from}");
            }
        }
    }
}
