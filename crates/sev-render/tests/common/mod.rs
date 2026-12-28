//! Procedural stand-ins for the game's models, in the spec's node trees and colours.
#![allow(dead_code)]

pub mod glb;

use glam::{Vec2, Vec3};
use glb::{write_glb, Colours, Geo, GlbNode};
use sev_render::Lantern;

pub fn rgb(r: u8, g: u8, b: u8) -> [f32; 4] {
    let l = |v: u8| (v as f32 / 255.0).powf(2.2);
    [l(r), l(g), l(b), 0.0]
}

pub fn lit(r: u8, g: u8, b: u8, emissive: f32) -> [f32; 4] {
    let mut c = rgb(r, g, b);
    c[3] = emissive;
    c
}

fn hash(a: i32, b: i32) -> f32 {
    let v = (a as f32 * 12.9898 + b as f32 * 78.233).sin() * 43758.547;
    v - v.floor()
}

pub struct Arena {
    pub glb: Vec<u8>,
    pub lanterns: Vec<Lantern>,
    pub blockers: Vec<(Vec2, Vec2, f32)>,
}

fn v2(v: &serde_json::Value) -> Vec2 {
    Vec2::new(
        v[0].as_f64().unwrap_or(0.0) as f32,
        v[1].as_f64().unwrap_or(0.0) as f32,
    )
}

pub fn arena() -> Arena {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("../../../sev-sim/assets/arena.json"))
            .expect("arena.json");
    let list = |k: &str| json[k].as_array().cloned().unwrap_or_default();
    let num = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0) as f32;
    let lanterns: Vec<Lantern> = list("lanterns")
        .iter()
        .map(|l| Lantern {
            pos: Vec3::new(num(&l["pos"][0]), num(&l["pos"][1]), num(&l["pos"][2])),
            radius: num(&l["radius"]),
            intensity: num(&l["intensity"]),
        })
        .collect();
    let mut blockers = Vec::new();
    let mut nodes = vec![GlbNode::new("root", None, Vec3::ZERO, Geo::default())];
    let mut add =
        |name: String, at: Vec3, geo: Geo| nodes.push(GlbNode::new(&name, Some(0), at, geo));

    // Paving: bevelled flags in quiet cool values over a darker bed.
    let mut floor = Geo::default();
    let y = -0.04;
    floor.quad(
        [
            Vec3::new(-40.0, y, 30.0),
            Vec3::new(40.0, y, 30.0),
            Vec3::new(40.0, y, -30.0),
            Vec3::new(-40.0, y, -30.0),
        ],
        rgb(44, 42, 66),
    );
    let tile = 1.6;
    for i in -16..16 {
        for k in -11..11 {
            let c = Vec2::new(
                (i as f32 + 0.5) * tile + if k % 2 == 0 { 0.4 } else { -0.4 },
                (k as f32 + 0.5) * tile,
            );
            if c.x.abs() > 25.0 || c.y.abs() > 18.0 {
                continue;
            }
            if c.x > 7.0 && c.x < 19.0 && c.y.abs() > 2.2 && c.y.abs() < 9.0 {
                continue;
            }
            let h = hash(i, k);
            let square = c.x.abs() < 7.0 && c.y.abs() < 7.0;
            let base = if square {
                [96.0, 92.0, 128.0]
            } else {
                [78.0, 76.0, 112.0]
            };
            let s = 0.92 + h * 0.16;
            floor.block(
                Vec3::new(c.x, -0.06, c.y),
                Vec3::new(tile * 0.5 - 0.035, 0.06, tile * 0.5 - 0.035),
                0.05,
                rgb(
                    (base[0] * s) as u8,
                    (base[1] * s) as u8,
                    (base[2] * s) as u8,
                ),
            );
        }
    }
    add("static_floor".into(), Vec3::ZERO, floor);

    for b in list("blocks") {
        let (min, max) = (v2(&b["min"]), v2(&b["max"]));
        let h = num(&b["height"]);
        let id = b["id"].as_str().unwrap_or("x").to_string();
        let c = (min + max) * 0.5;
        let half = (max - min) * 0.5;
        if b["kind"] == "pond" {
            let mut water = Geo::default();
            water.quad(
                [
                    Vec3::new(-half.x, 0.0, half.y),
                    Vec3::new(half.x, 0.0, half.y),
                    Vec3::new(half.x, 0.0, -half.y),
                    Vec3::new(-half.x, 0.0, -half.y),
                ],
                rgb(20, 58, 86),
            );
            add(
                format!("static_water_{id}"),
                Vec3::new(c.x, -0.02, c.y),
                water,
            );
            let mut rim = Geo::default();
            for (p, s) in [
                (Vec3::new(0.0, 0.08, half.y), Vec3::new(half.x, 0.1, 0.18)),
                (Vec3::new(0.0, 0.08, -half.y), Vec3::new(half.x, 0.1, 0.18)),
                (Vec3::new(half.x, 0.08, 0.0), Vec3::new(0.18, 0.1, half.y)),
                (Vec3::new(-half.x, 0.08, 0.0), Vec3::new(0.18, 0.1, half.y)),
            ] {
                rim.block(p, s, 0.06, rgb(122, 112, 138));
            }
            add(format!("static_rim_{id}"), Vec3::new(c.x, 0.0, c.y), rim);
            continue;
        }
        blockers.push((min, max, h));
        let mut wall = Geo::default();
        let stall = b["kind"] == "stall";
        let wall_colour = if stall {
            rgb(150, 92, 62)
        } else {
            rgb(112, 82, 96)
        };
        wall.block(
            Vec3::new(0.0, h * 0.5, 0.0),
            Vec3::new(half.x - 0.1, h * 0.5, half.y - 0.1),
            0.1,
            wall_colour,
        );
        // Lit paper windows and timber posts on the front.
        let windows = (half.x * 1.2) as i32;
        for w in 0..windows.max(1) {
            let x = -half.x + (w as f32 + 0.5) * half.x * 2.0 / windows.max(1) as f32;
            if !stall {
                wall.block(
                    Vec3::new(x, h * 0.36, half.y - 0.08),
                    Vec3::new(0.42, 0.5, 0.05),
                    0.02,
                    lit(255, 176, 92, 0.45),
                );
                wall.block(
                    Vec3::new(x, h * 0.36, half.y - 0.02),
                    Vec3::new(0.035, 0.5, 0.03),
                    0.01,
                    rgb(58, 34, 40),
                );
                wall.block(
                    Vec3::new(x + 0.62, h * 0.45, half.y - 0.05),
                    Vec3::new(0.09, h * 0.45, 0.09),
                    0.03,
                    rgb(66, 38, 42),
                );
            }
        }
        add(format!("static_wall_{id}"), Vec3::new(c.x, 0.0, c.y), wall);
        let mut roof = Geo::default();
        let tone = if stall {
            rgb(176, 62, 70)
        } else {
            rgb(58, 66, 104)
        };
        let ridge = if stall {
            rgb(226, 190, 140)
        } else {
            rgb(92, 100, 142)
        };
        roof.block(
            Vec3::new(0.0, 0.12, 0.0),
            Vec3::new(half.x + 0.2, 0.14, half.y + 0.2),
            0.1,
            tone,
        );
        let rows = (half.x * 2.0 / 0.8) as i32;
        for r in 0..rows {
            let x = -half.x + (r as f32 + 0.5) * 0.8;
            roof.block(
                Vec3::new(x, 0.32, 0.0),
                Vec3::new(0.16, 0.1, half.y + 0.12),
                0.08,
                tone,
            );
        }
        roof.block(
            Vec3::new(0.0, 0.46, 0.0),
            Vec3::new(half.x, 0.12, 0.22),
            0.08,
            ridge,
        );
        add(format!("fade_roof_{id}"), Vec3::new(c.x, h, c.y), roof);
    }
    for p in list("posts") {
        let at = v2(&p["pos"]);
        let r = num(&p["radius"]);
        blockers.push((at - Vec2::splat(r), at + Vec2::splat(r), 2.4));
        let mut g = Geo::default();
        g.lathe(
            Vec3::ZERO,
            &[
                (r, 0.0),
                (r * 0.85, 2.3),
                (r * 1.3, 2.4),
                (r * 1.3, 2.6),
                (0.0, 2.7),
            ],
            12,
            rgb(188, 58, 48),
        );
        add(
            format!("static_post_{}", p["id"].as_str().unwrap_or("x")),
            Vec3::new(at.x, 0.0, at.y),
            g,
        );
    }
    for b in list("barriers") {
        let (min, max) = (v2(&b["min"]), v2(&b["max"]));
        let h = num(&b["height"]);
        blockers.push((min, max, h));
        let c = (min + max) * 0.5;
        let half = (max - min) * 0.5;
        let mut g = Geo::default();
        g.block(
            Vec3::new(0.0, h * 0.5, 0.0),
            Vec3::new(half.x, h * 0.5, half.y),
            0.08,
            rgb(132, 86, 70),
        );
        add(
            format!("static_barrier_{}", b["id"].as_str().unwrap_or("x")),
            Vec3::new(c.x, 0.0, c.y),
            g,
        );
    }
    for s in list("spawns") {
        let at = v2(&s["pos"]);
        let along_x = num(&s["facing"][0]) == 0.0;
        let mut g = Geo::default();
        let side = if along_x { Vec3::X } else { Vec3::Z };
        for k in [-1.6, 1.6] {
            g.lathe(
                side * k,
                &[(0.2, 0.0), (0.17, 3.0), (0.0, 3.0)],
                10,
                rgb(198, 62, 46),
            );
        }
        for (y, len, th) in [(3.05, 2.3, 0.18), (2.45, 1.9, 0.1)] {
            let half = if along_x {
                Vec3::new(len, th, 0.14)
            } else {
                Vec3::new(0.14, th, len)
            };
            g.block(Vec3::Y * y, half, 0.06, rgb(198, 62, 46));
        }
        add(
            format!("fade_torii_{}", s["id"].as_str().unwrap_or("x")),
            Vec3::new(at.x, 0.0, at.y),
            g,
        );
    }
    for (i, l) in lanterns.iter().enumerate() {
        let mut g = Geo::default();
        let glow = lit(255, 150, 70, 0.55);
        g.lathe(
            Vec3::ZERO,
            &[
                (0.0, -0.75),
                (0.16, -0.72),
                (0.30, -0.52),
                (0.30, -0.34),
                (0.16, -0.14),
                (0.0, -0.12),
            ],
            12,
            glow,
        );
        g.lathe(
            Vec3::ZERO,
            &[(0.19, -0.14), (0.19, -0.05), (0.0, -0.02)],
            10,
            rgb(60, 30, 36),
        );
        g.lathe(
            Vec3::ZERO,
            &[(0.0, -0.84), (0.17, -0.78), (0.17, -0.72)],
            10,
            rgb(60, 30, 36),
        );
        add(format!("lantern_{i}"), l.pos, g);
    }
    let mut bell = Geo::default();
    bell.lathe(
        Vec3::ZERO,
        &[
            (0.85, -1.6),
            (0.75, -1.45),
            (0.62, -0.7),
            (0.45, -0.3),
            (0.0, -0.15),
        ],
        18,
        rgb(176, 138, 66),
    );
    let b = &json["bell"];
    add(
        "bell".into(),
        Vec3::new(num(&b[0]), num(&b[1]), num(&b[2])),
        bell,
    );
    Arena {
        glb: write_glb(&nodes, Colours::F32Rgba),
        lanterns,
        blockers,
    }
}

struct Tree(Vec<GlbNode>);

impl Tree {
    fn add(&mut self, name: &str, parent: &str, offset: Vec3, geo: Geo) {
        let parent = self.0.iter().position(|n| n.name == parent);
        self.0.push(GlbNode::new(name, parent, offset, geo));
    }
}

#[derive(Clone, Copy)]
pub enum Kind {
    Shuffler,
    Sprinter,
    Boxer,
}

fn disc(c: [f32; 4], r: f32) -> Geo {
    let mut g = Geo::default();
    g.lathe(
        Vec3::ZERO,
        &[(0.0, -0.02), (r, -0.01), (r, 0.01), (0.0, 0.02)],
        12,
        c,
    );
    g
}

pub fn zombie(kind: Kind) -> Vec<u8> {
    let skin = rgb(150, 222, 62);
    let (shirt, trousers) = match kind {
        Kind::Shuffler => (rgb(112, 92, 150), rgb(84, 70, 66)),
        Kind::Sprinter => (rgb(232, 196, 62), rgb(52, 62, 112)),
        Kind::Boxer => (rgb(214, 214, 224), rgb(150, 58, 90)),
    };
    let shoe = rgb(62, 40, 46);
    let cap = lit(255, 214, 170, 0.25);
    let mut t = Tree(vec![GlbNode::new("root", None, Vec3::ZERO, Geo::default())]);
    let g = |f: &dyn Fn(&mut Geo)| {
        let mut geo = Geo::default();
        f(&mut geo);
        geo
    };
    t.add(
        "pelvis",
        "root",
        Vec3::new(0.0, 0.85, 0.0),
        g(&|m| m.ball(Vec3::ZERO, 0.21, trousers)),
    );
    t.add(
        "cap_waist_pelvis",
        "pelvis",
        Vec3::new(0.0, 0.1, 0.0),
        disc(cap, 0.2),
    );
    t.add(
        "torso",
        "pelvis",
        Vec3::new(0.0, 0.08, 0.0),
        g(&|m| {
            m.lathe(
                Vec3::ZERO,
                &[
                    (0.0, -0.02),
                    (0.2, 0.0),
                    (0.27, 0.36),
                    (0.22, 0.5),
                    (0.0, 0.56),
                ],
                12,
                shirt,
            )
        }),
    );
    t.add("cap_waist_torso", "torso", Vec3::ZERO, disc(cap, 0.2));
    t.add(
        "head",
        "torso",
        Vec3::new(0.0, 0.52, 0.03),
        g(&|m| {
            m.ball(Vec3::new(0.0, 0.25, 0.0), 0.28, skin);
            m.ball(Vec3::new(0.11, 0.3, 0.23), 0.08, lit(255, 250, 210, 0.3));
            m.ball(Vec3::new(-0.11, 0.3, 0.23), 0.06, lit(255, 250, 210, 0.3));
            m.ball(Vec3::new(0.11, 0.3, 0.30), 0.028, rgb(20, 16, 30));
            m.ball(Vec3::new(-0.11, 0.3, 0.285), 0.022, rgb(20, 16, 30));
            m.block(
                Vec3::new(0.0, 0.12, 0.24),
                Vec3::new(0.13, 0.035, 0.05),
                0.02,
                rgb(70, 40, 66),
            );
            match kind {
                Kind::Shuffler => m.block(
                    Vec3::new(0.05, 0.53, -0.02),
                    Vec3::new(0.14, 0.07, 0.14),
                    0.05,
                    rgb(96, 128, 60),
                ),
                Kind::Sprinter => m.lathe(
                    Vec3::new(0.0, 0.3, 0.0),
                    &[(0.285, 0.04), (0.29, 0.13), (0.285, 0.14)],
                    14,
                    rgb(232, 76, 60),
                ),
                Kind::Boxer => m.lathe(
                    Vec3::new(0.0, 0.3, 0.0),
                    &[(0.29, 0.06), (0.24, 0.2), (0.0, 0.3)],
                    14,
                    rgb(52, 40, 70),
                ),
            }
        }),
    );
    for (s, x) in [("l", 1.0f32), ("r", -1.0)] {
        t.add(
            &format!("thigh_{s}"),
            "pelvis",
            Vec3::new(x * 0.13, -0.05, 0.0),
            g(&|m| m.limb(0.0, 0.37, 0.105, 0.085, trousers)),
        );
        t.add(
            &format!("shin_{s}"),
            &format!("thigh_{s}"),
            Vec3::new(0.0, -0.38, 0.0),
            g(&|m| m.limb(0.0, 0.34, 0.085, 0.07, trousers)),
        );
        t.add(
            &format!("foot_{s}"),
            &format!("shin_{s}"),
            Vec3::new(0.0, -0.36, 0.0),
            g(&|m| {
                m.block(
                    Vec3::new(0.0, -0.01, 0.08),
                    Vec3::new(0.11, 0.07, 0.19),
                    0.05,
                    shoe,
                )
            }),
        );
        t.add(
            &format!("upper_arm_{s}"),
            "torso",
            Vec3::new(x * 0.31, 0.43, 0.0),
            g(&|m| m.limb(0.0, 0.25, 0.085, 0.07, shirt)),
        );
        t.add(
            &format!("cap_shoulder_{s}_torso"),
            "torso",
            Vec3::new(x * 0.25, 0.43, 0.0),
            disc(cap, 0.09),
        );
        t.add(
            &format!("cap_shoulder_{s}_arm"),
            &format!("upper_arm_{s}"),
            Vec3::ZERO,
            disc(cap, 0.09),
        );
        t.add(
            &format!("forearm_{s}"),
            &format!("upper_arm_{s}"),
            Vec3::new(0.0, -0.27, 0.0),
            g(&|m| m.limb(0.0, 0.23, 0.07, 0.065, skin)),
        );
        t.add(
            &format!("cap_wrist_{s}_arm"),
            &format!("forearm_{s}"),
            Vec3::new(0.0, -0.25, 0.0),
            disc(cap, 0.07),
        );
        t.add(
            &format!("palm_{s}"),
            &format!("forearm_{s}"),
            Vec3::new(0.0, -0.26, 0.0),
            g(&|m| match kind {
                Kind::Boxer => m.ball(Vec3::new(0.0, -0.11, 0.02), 0.17, rgb(232, 62, 56)),
                _ => m.block(
                    Vec3::new(0.0, -0.07, 0.0),
                    Vec3::new(0.085, 0.08, 0.05),
                    0.03,
                    skin,
                ),
            }),
        );
        t.add(
            &format!("cap_wrist_{s}_hand"),
            &format!("palm_{s}"),
            Vec3::ZERO,
            disc(cap, 0.07),
        );
        t.add(
            &format!("cap_fingers_{s}_palm"),
            &format!("palm_{s}"),
            Vec3::new(0.0, -0.15, 0.0),
            disc(cap, 0.05),
        );
        t.add(
            &format!("fingers_{s}"),
            &format!("palm_{s}"),
            Vec3::new(0.0, -0.15, 0.0),
            g(&|m| {
                if !matches!(kind, Kind::Boxer) {
                    m.block(
                        Vec3::new(0.0, -0.05, 0.0),
                        Vec3::new(0.085, 0.055, 0.04),
                        0.025,
                        skin,
                    )
                }
            }),
        );
        t.add(
            &format!("cap_fingers_{s}_fingers"),
            &format!("fingers_{s}"),
            Vec3::ZERO,
            disc(cap, 0.05),
        );
    }
    write_glb(&t.0, Colours::U16Rgba)
}

pub fn samurai(turquoise: bool) -> Vec<u8> {
    let armour = if turquoise {
        rgb(30, 196, 200)
    } else {
        rgb(232, 66, 40)
    };
    let dark = if turquoise {
        rgb(24, 70, 100)
    } else {
        rgb(104, 30, 40)
    };
    let gold = rgb(236, 188, 86);
    let skin = rgb(240, 190, 150);
    let mut t = Tree(vec![GlbNode::new("root", None, Vec3::ZERO, Geo::default())]);
    let g = |f: &dyn Fn(&mut Geo)| {
        let mut geo = Geo::default();
        f(&mut geo);
        geo
    };
    t.add(
        "pelvis",
        "root",
        Vec3::new(0.0, 0.82, 0.0),
        g(&|m| {
            m.lathe(
                Vec3::ZERO,
                &[(0.0, -0.18), (0.34, -0.2), (0.2, 0.08), (0.0, 0.1)],
                10,
                dark,
            )
        }),
    );
    t.add(
        "torso",
        "pelvis",
        Vec3::new(0.0, 0.06, 0.0),
        g(&|m| {
            m.lathe(
                Vec3::ZERO,
                &[
                    (0.0, 0.0),
                    (0.2, 0.0),
                    (0.27, 0.36),
                    (0.2, 0.46),
                    (0.0, 0.5),
                ],
                8,
                armour,
            );
            m.block(
                Vec3::new(0.0, 0.08, 0.0),
                Vec3::new(0.23, 0.05, 0.23),
                0.02,
                gold,
            );
        }),
    );
    t.add(
        "head",
        "torso",
        Vec3::new(0.0, 0.48, 0.02),
        g(&|m| {
            m.ball(Vec3::new(0.0, 0.16, 0.02), 0.19, skin);
            m.lathe(
                Vec3::new(0.0, 0.16, 0.0),
                &[(0.33, -0.02), (0.24, 0.1), (0.18, 0.2), (0.0, 0.26)],
                14,
                armour,
            );
            m.ball(Vec3::new(0.0, 0.43, 0.0), 0.05, gold);
            for x in [-1.0f32, 1.0] {
                if turquoise {
                    m.block(
                        Vec3::new(x * 0.22, 0.36, 0.1),
                        Vec3::new(0.13, 0.03, 0.03),
                        0.02,
                        gold,
                    );
                    m.block(
                        Vec3::new(x * 0.34, 0.47, 0.1),
                        Vec3::new(0.035, 0.13, 0.03),
                        0.02,
                        gold,
                    );
                } else {
                    m.block(
                        Vec3::new(x * 0.11, 0.36, 0.17),
                        Vec3::new(0.09, 0.035, 0.03),
                        0.02,
                        gold,
                    );
                    m.block(
                        Vec3::new(x * 0.22, 0.47, 0.17),
                        Vec3::new(0.035, 0.11, 0.03),
                        0.02,
                        gold,
                    );
                }
            }
        }),
    );
    for (s, x) in [("l", 1.0f32), ("r", -1.0)] {
        t.add(
            &format!("thigh_{s}"),
            "pelvis",
            Vec3::new(x * 0.14, -0.08, 0.0),
            g(&|m| m.limb(0.0, 0.33, 0.12, 0.09, dark)),
        );
        t.add(
            &format!("shin_{s}"),
            &format!("thigh_{s}"),
            Vec3::new(0.0, -0.36, 0.0),
            g(&|m| m.limb(0.0, 0.3, 0.09, 0.08, armour)),
        );
        t.add(
            &format!("foot_{s}"),
            &format!("shin_{s}"),
            Vec3::new(0.0, -0.33, 0.0),
            g(&|m| {
                m.block(
                    Vec3::new(0.0, -0.01, 0.07),
                    Vec3::new(0.1, 0.05, 0.16),
                    0.04,
                    rgb(70, 46, 50),
                )
            }),
        );
        t.add(
            &format!("upper_arm_{s}"),
            "torso",
            Vec3::new(x * 0.30, 0.4, 0.0),
            g(&|m| {
                m.lathe(
                    Vec3::new(x * 0.06, 0.0, 0.0),
                    &[(0.0, -0.3), (0.2, -0.28), (0.13, 0.04), (0.0, 0.11)],
                    8,
                    armour,
                );
                m.block(
                    Vec3::new(x * 0.1, 0.06, 0.0),
                    Vec3::new(0.14, 0.035, 0.17),
                    0.03,
                    gold,
                );
            }),
        );
        t.add(
            &format!("forearm_{s}"),
            &format!("upper_arm_{s}"),
            Vec3::new(0.0, -0.27, 0.0),
            g(&|m| m.limb(0.0, 0.2, 0.085, 0.07, dark)),
        );
        t.add(
            &format!("hand_{s}"),
            &format!("forearm_{s}"),
            Vec3::new(0.0, -0.24, 0.0),
            g(&|m| m.ball(Vec3::new(0.0, -0.05, 0.0), 0.08, skin)),
        );
    }
    let mut parent = "torso".to_string();
    for i in 0..3 {
        let name = format!("scarf_{i}");
        let at = if i == 0 {
            Vec3::new(0.0, 0.46, -0.2)
        } else {
            Vec3::new(0.0, -0.22, -0.04)
        };
        t.add(
            &name,
            &parent,
            at,
            g(&|m| {
                m.block(
                    Vec3::new(0.0, -0.11, 0.0),
                    Vec3::new(0.11 - i as f32 * 0.02, 0.13, 0.025),
                    0.015,
                    lit(255, 244, 214, 0.0),
                )
            }),
        );
        parent = name;
    }
    let mut sword = Geo::default();
    sword.block(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.035, 0.035, 0.2),
        0.02,
        rgb(60, 36, 44),
    );
    sword.block(
        Vec3::new(0.0, 0.0, 0.22),
        Vec3::new(0.1, 0.1, 0.02),
        0.01,
        gold,
    );
    sword.block(
        Vec3::new(0.0, 0.0, 1.48),
        Vec3::new(0.018, 0.07, 1.22),
        0.015,
        lit(222, 240, 255, 0.45),
    );
    t.0.push(GlbNode::new("sword", None, Vec3::ZERO, sword));
    write_glb(&t.0, Colours::U8Rgba)
}

pub fn props() -> Vec<u8> {
    let mut barrel = Geo::default();
    barrel.lathe(
        Vec3::ZERO,
        &[
            (0.0, -0.45),
            (0.32, -0.44),
            (0.42, 0.0),
            (0.32, 0.44),
            (0.0, 0.45),
        ],
        14,
        rgb(166, 104, 60),
    );
    let mut star = Geo::default();
    star.block(
        Vec3::ZERO,
        Vec3::new(0.12, 0.02, 0.12),
        0.01,
        lit(255, 236, 170, 0.3),
    );
    write_glb(
        &[
            GlbNode::new("barrel", None, Vec3::ZERO, barrel),
            GlbNode::new("paper_star", None, Vec3::ZERO, star),
        ],
        Colours::F32Rgb,
    )
}

/// Every stand-in model under its library key.
pub fn files(arena: &Arena) -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("zombie_shuffler", zombie(Kind::Shuffler)),
        ("zombie_sprinter", zombie(Kind::Sprinter)),
        ("zombie_boxer", zombie(Kind::Boxer)),
        ("samurai_a", samurai(false)),
        ("samurai_b", samurai(true)),
        ("arena", arena.glb.clone()),
        ("props", props()),
    ]
}
pub mod stage;
