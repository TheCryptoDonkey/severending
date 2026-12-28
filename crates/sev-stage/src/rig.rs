//! Reads the node trees of the models into fixed joint tables. Every offset comes from the file: the shuffler, for one, is lopsided.

use crate::math::{v3, Limb};
use crate::paint::HEADS;
use glam::Vec3;
use sev_render::{MeshId, Model};
use sev_sim::{Parts, Piece, Shape, ZombieKind};

/// Joints of a zombie, parents first.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum J {
    Pelvis,
    ThighL,
    ShinL,
    FootL,
    ThighR,
    ShinR,
    FootR,
    Torso,
    Head,
    LidL,
    LidR,
    Jaw,
    UpperL,
    ForeL,
    PalmL,
    FingersL,
    UpperR,
    ForeR,
    PalmR,
    FingersR,
}
pub const JN: usize = 20;

/// The first joint above the waist: whatever comes before it goes with the legs.
pub const ABOVE: usize = J::Torso as usize;

/// Kinds there are, and the place of each: the order in which the renderer has their outfits.
pub const KINDS: usize = 8;
pub fn row(kind: ZombieKind) -> usize {
    match kind {
        ZombieKind::Shuffler => 0,
        ZombieKind::Sprinter => 1,
        ZombieKind::Boxer => 2,
        ZombieKind::Hugger => 3,
        ZombieKind::Drummer => 4,
        ZombieKind::Stitcher => 5,
        ZombieKind::Rammer => 6,
        ZombieKind::Lobber => 7,
    }
}

/// What a body is from the waist up, and what it walks on. Whatever has not got both is of one kind.
pub fn halves(p: &Piece) -> (ZombieKind, ZombieKind) {
    (p.kind, if p.shape == Shape::Whole { p.legs } else { p.kind })
}

/// The place of a torso on these legs among the rigs of all bodies there can be.
pub fn body((torso, legs): (ZombieKind, ZombieKind)) -> usize {
    row(torso) * KINDS + row(legs)
}

/// Name, parent, the part that owns it and a stand-in offset for a missing file.
const ZOMBIE: [(&str, Option<J>, Parts, [f32; 3]); JN] = {
    use J::*;
    const T: Parts = Parts::HEAD_TORSO;
    // A leg belongs to a pair and, cut from the other, to itself. The pelvis goes with neither of the two.
    const L: Parts = Parts::LEGS.with(Parts::LEG_L);
    const R: Parts = Parts::LEGS.with(Parts::LEG_R);
    [
        ("pelvis", None, Parts::LEGS, [0.0, 0.85, 0.0]),
        ("thigh_l", Some(Pelvis), L, [0.14, -0.11, 0.0]),
        ("shin_l", Some(ThighL), L, [0.015, -0.3, 0.0]),
        ("foot_l", Some(ShinL), L, [0.015, -0.27, 0.0]),
        ("thigh_r", Some(Pelvis), R, [-0.14, -0.11, 0.0]),
        ("shin_r", Some(ThighR), R, [-0.015, -0.3, 0.0]),
        ("foot_r", Some(ShinR), R, [-0.015, -0.27, 0.0]),
        ("torso", None, T, [0.0, 0.85, 0.0]),
        ("head", Some(Torso), T, [0.0, 0.32, 0.0]),
        ("eyelid_l", Some(Head), T, [0.108, 0.39, 0.12]),
        ("eyelid_r", Some(Head), T, [-0.108, 0.39, 0.12]),
        ("jaw", Some(Head), T, [0.0, 0.19, -0.058]),
        ("upper_arm_l", Some(Torso), Parts::ARM_L, [0.29, 0.3, 0.0]),
        ("forearm_l", Some(UpperL), Parts::ARM_L, [0.05, -0.24, 0.0]),
        ("palm_l", Some(ForeL), Parts::PALM_L, [0.03, -0.21, 0.0]),
        ("fingers_l", Some(PalmL), Parts::FINGERS_L, [0.005, -0.115, 0.0]),
        ("upper_arm_r", Some(Torso), Parts::ARM_R, [-0.29, 0.3, 0.0]),
        ("forearm_r", Some(UpperR), Parts::ARM_R, [-0.05, -0.24, 0.0]),
        ("palm_r", Some(ForeR), Parts::PALM_R, [-0.03, -0.21, 0.0]),
        ("fingers_r", Some(PalmR), Parts::FINGERS_R, [-0.005, -0.115, 0.0]),
    ]
};

pub fn parent(j: usize) -> Option<usize> {
    ZOMBIE[j].1.map(|p| p as usize)
}
pub fn part_of(j: usize) -> Parts {
    ZOMBIE[j].2
}

/// The part that owns a body node of a zombie model, by name. End faces are not body nodes.
pub fn node_part(name: &str) -> Option<Parts> {
    // The other two heads and their lids and jaws are numbered.
    let name = name.strip_suffix("_1").or_else(|| name.strip_suffix("_2")).unwrap_or(name);
    ZOMBIE.iter().find(|n| n.0 == name).map(|n| n.2)
}

/// The joint a piece hangs from: the topmost one it still has. For a whole zombie that is the torso, at the waist.
pub fn root_joint(parts: Parts) -> usize {
    use J::*;
    let order = [
        (Parts::HEAD_TORSO, Torso),
        (Parts::LEGS, Pelvis),
        (Parts::LEG_L, ThighL),
        (Parts::LEG_R, ThighR),
        (Parts::ARM_L, UpperL),
        (Parts::ARM_R, UpperR),
        (Parts::PALM_L, PalmL),
        (Parts::PALM_R, PalmR),
        (Parts::FINGERS_L, FingersL),
    ];
    order.iter().find(|(p, _)| parts.any(*p)).map_or(FingersR, |x| x.1) as usize
}

/// An end face: shown when its own side of the seam is here and the other side is not. See [`cap_shows`].
#[derive(Clone, Copy, Debug)]
pub struct Cap {
    pub joint: usize,
    pub offset: Vec3,
    pub mesh: Option<MeshId>,
}

const CAPS: [(&str, J, Parts, Parts); 16] = {
    use J::*;
    const T: Parts = Parts::HEAD_TORSO;
    [
        ("cap_waist_pelvis", Pelvis, Parts::LEGS, T),
        ("cap_waist_torso", Torso, T, Parts::LEGS),
        ("cap_shoulder_l_torso", Torso, T, Parts::ARM_L),
        ("cap_shoulder_r_torso", Torso, T, Parts::ARM_R),
        ("cap_shoulder_l_arm", UpperL, Parts::ARM_L, T),
        ("cap_shoulder_r_arm", UpperR, Parts::ARM_R, T),
        ("cap_wrist_l_arm", ForeL, Parts::ARM_L, Parts::PALM_L),
        ("cap_wrist_r_arm", ForeR, Parts::ARM_R, Parts::PALM_R),
        ("cap_wrist_l_hand", PalmL, Parts::PALM_L, Parts::ARM_L),
        ("cap_wrist_r_hand", PalmR, Parts::PALM_R, Parts::ARM_R),
        ("cap_fingers_l_palm", PalmL, Parts::PALM_L, Parts::FINGERS_L),
        ("cap_fingers_r_palm", PalmR, Parts::PALM_R, Parts::FINGERS_R),
        ("cap_fingers_l_fingers", FingersL, Parts::FINGERS_L, Parts::PALM_L),
        ("cap_fingers_r_fingers", FingersR, Parts::FINGERS_R, Parts::PALM_R),
        // Only on a leg by itself: under a pelvis they would stick out.
        ("cap_hip_l", ThighL, Parts::LEG_L, Parts::LEGS),
        ("cap_hip_r", ThighR, Parts::LEG_R, Parts::LEGS),
    ]
};

pub const CAP_N: usize = CAPS.len();

/// Whether an end face has a rag of trouser hanging from it, as the hips have. See [`crate::paint::rag_tint`].
pub fn cap_has_rag(n: usize) -> bool {
    matches!(CAPS[n].1, J::ThighL | J::ThighR)
}

/// Whether a mask shows an end face.
pub fn cap_shows(n: usize, parts: Parts) -> bool {
    parts.any(CAPS[n].2) && !parts.any(CAPS[n].3)
}

/// A ball that stands for some of the body when it touches the floor.
#[derive(Clone, Copy, Debug)]
pub struct Bump {
    pub joint: usize,
    pub at: Vec3,
    pub r: f32,
}

/// One of a kind's heads: the joints that are its own, in the order of [`HEAD_JOINTS`].
#[derive(Clone, Copy, Debug)]
pub struct Head {
    pub offset: [Vec3; 4],
    pub mesh: [Option<MeshId>; 4],
}
pub const HEAD_JOINTS: [J; 4] = [J::Head, J::LidL, J::LidR, J::Jaw];

#[derive(Clone)]
pub struct ZombieRig {
    /// Which outfits it wears, as the renderer lists them: below the waist, above it.
    pub rows: [usize; 2],
    /// The strip and the thread round the waist of a body of two kinds.
    pub seam: Option<(Vec3, MeshId)>,
    pub heads: [Head; HEADS],
    /// From the parent joint. For the torso and pelvis, whose parent is the ground, this is the waist.
    pub offset: [Vec3; JN],
    pub mesh: [Option<MeshId>; JN],
    pub caps: [Cap; CAP_N],
    /// Left, right.
    pub leg: [Limb; 2],
    pub arm: [Limb; 2],
    pub waist: f32,
    /// Height of the ankle above the sole.
    pub ankle: f32,
    /// How far each foot sticks out in front of its ankle.
    pub toe: [f32; 2],
    /// How much higher its waist has to be when it lies on its front, for being so deep in the chest.
    pub bulk: f32,
    pub bumps: Vec<Bump>,
}

fn node(model: &Model, name: &str, fallback: [f32; 3]) -> (Vec3, Option<MeshId>) {
    match model.find(name) {
        Some(i) => (model.nodes[i].offset, model.nodes[i].mesh),
        None => (Vec3::from_array(fallback), None),
    }
}

impl ZombieRig {
    pub fn new(kind: ZombieKind, model: &Model) -> ZombieRig {
        let nodes: [_; JN] = std::array::from_fn(|j| node(model, ZOMBIE[j].0, ZOMBIE[j].3));
        let offset = nodes.map(|n| n.0);
        let heads = std::array::from_fn(|h| {
            let own = HEAD_JOINTS.map(|j| {
                let j = j as usize;
                if h == 0 {
                    nodes[j]
                } else {
                    // A file without the others shows everybody the first.
                    match model.find(&format!("{}_{h}", ZOMBIE[j].0)) {
                        Some(i) => (model.nodes[i].offset, model.nodes[i].mesh),
                        None => nodes[j],
                    }
                }
            });
            Head { offset: own.map(|n| n.0), mesh: own.map(|n| n.1) }
        });
        let caps = CAPS.map(|(name, joint, ..)| {
            let (offset, mesh) = node(model, name, [0.0; 3]);
            Cap { joint: joint as usize, offset, mesh }
        });
        let at = |j: J| offset[j as usize];
        let limb = |a: J, b: J, hinge| Limb::new(at(a), at(b), hinge);
        let waist = at(J::Torso).y;
        let toe = match kind {
            ZombieKind::Shuffler => [0.2, 0.48],
            ZombieKind::Sprinter => [0.28, 0.28],
            ZombieKind::Boxer => [0.24, 0.24],
            ZombieKind::Rammer | ZombieKind::Lobber => [0.31, 0.31],
            ZombieKind::Hugger | ZombieKind::Stitcher => [0.26, 0.26],
            ZombieKind::Drummer => [0.23, 0.23],
        };
        ZombieRig {
            rows: [row(kind); 2],
            seam: None,
            heads,
            offset,
            mesh: nodes.map(|n| n.1),
            caps,
            leg: [limb(J::ShinL, J::FootL, Vec3::X), limb(J::ShinR, J::FootR, Vec3::X)],
            arm: [limb(J::ForeL, J::PalmL, Vec3::NEG_X), limb(J::ForeR, J::PalmR, Vec3::NEG_X)],
            waist,
            ankle: (waist + at(J::ThighL).y + at(J::ShinL).y + at(J::FootL).y).max(0.05),
            toe,
            bulk: match kind {
                ZombieKind::Rammer => 0.17,
                ZombieKind::Stitcher => 0.04,
                _ => 0.0,
            },
            bumps: bumps(kind),
        }
    }
    /// The body of `torso` on `legs`, `model` being that of the torso: everything below the waist is the legs' own, and a thread holds the two together.
    pub fn sewn(torso: &ZombieRig, legs: &ZombieRig, model: &Model) -> ZombieRig {
        let mut rig = torso.clone();
        rig.rows[0] = legs.rows[0];
        rig.offset[..ABOVE].copy_from_slice(&legs.offset[..ABOVE]);
        rig.mesh[..ABOVE].copy_from_slice(&legs.mesh[..ABOVE]);
        for (own, theirs) in rig.caps.iter_mut().zip(&legs.caps).filter(|c| c.1.joint < ABOVE) {
            *own = *theirs;
        }
        (rig.leg, rig.waist, rig.ankle, rig.toe) = (legs.leg, legs.waist, legs.ankle, legs.toe);
        rig.bumps = legs.bumps.iter().filter(|b| b.joint < ABOVE).chain(torso.bumps.iter().filter(|b| b.joint >= ABOVE)).copied().collect();
        let (offset, mesh) = node(model, "seam_waist", [0.0; 3]);
        rig.seam = mesh.map(|m| (offset, m));
        rig
    }
    pub fn at(&self, j: J) -> Vec3 {
        self.offset[j as usize]
    }
    /// Where joint `j` sits for whoever wears `head`.
    pub fn offset_of(&self, j: usize, head: usize) -> Vec3 {
        match HEAD_JOINTS.iter().position(|&h| h as usize == j) {
            Some(k) => self.heads[head].offset[k],
            None => self.offset[j],
        }
    }
    pub fn mesh_of(&self, j: usize, head: usize) -> Option<MeshId> {
        match HEAD_JOINTS.iter().position(|&h| h as usize == j) {
            Some(k) => self.heads[head].mesh[k],
            None => self.mesh[j],
        }
    }
}

fn bumps(kind: ZombieKind) -> Vec<Bump> {
    use J::*;
    let mut out = Vec::new();
    let mut add = |j: J, x: f32, y: f32, z: f32, r: f32| out.push(Bump { joint: j as usize, at: v3(x, y, z), r });
    add(Pelvis, 0.0, -0.03, 0.0, 0.16);
    for (thigh, shin, foot, right) in [(ThighL, ShinL, FootL, false), (ThighR, ShinR, FootR, true)] {
        add(thigh, 0.0, 0.0, 0.0, 0.1);
        add(shin, 0.0, 0.0, 0.0, 0.09);
        if kind == ZombieKind::Shuffler && right {
            add(foot, -0.04, -0.07, 0.42, 0.1);
            add(foot, -0.04, -0.07, -0.12, 0.1);
        } else {
            add(foot, 0.0, -0.11, 0.18, 0.06);
            add(foot, 0.0, -0.11, -0.06, 0.06);
        }
        // Toes that reach further than those.
        match kind {
            ZombieKind::Rammer | ZombieKind::Lobber => add(foot, 0.0, -0.10, 0.29, 0.06),
            ZombieKind::Stitcher => add(foot, 0.0, -0.10, 0.20, 0.06),
            _ => {}
        }
    }
    if kind == ZombieKind::Rammer {
        // A broad seat, front and back.
        add(Pelvis, 0.0, -0.05, 0.08, 0.21);
        add(Pelvis, 0.0, -0.05, -0.08, 0.21);
    }
    add(Torso, 0.0, 0.12, 0.0, 0.17);
    add(Torso, 0.0, 0.34, 0.0, 0.19);
    add(Head, 0.0, 0.31, -0.02, 0.3);
    match kind {
        // The drum, front and rim: it is what a drummer lands on.
        ZombieKind::Drummer => {
            add(Torso, 0.0, 0.09, 0.46, 0.27);
            add(Torso, 0.0, 0.12, 0.66, 0.1);
        }
        // Broad.
        ZombieKind::Hugger | ZombieKind::Stitcher => {
            add(Torso, 0.24, 0.16, 0.0, 0.18);
            add(Torso, -0.24, 0.16, 0.0, 0.18);
            // The needle that hangs from its hip, lower than all the rest.
            if kind == ZombieKind::Stitcher {
                add(Torso, -0.44, -0.06, -0.29, 0.06);
            }
        }
        // A barrel in front, and the hump it carries behind its head.
        ZombieKind::Rammer => {
            add(Torso, 0.0, 0.32, 0.02, 0.36);
            add(Torso, 0.0, 0.72, -0.22, 0.38);
            add(Torso, 0.32, 0.45, -0.05, 0.20);
            add(Torso, -0.32, 0.45, -0.05, 0.20);
            add(Head, 0.0, 0.52, 0.18, 0.29);
        }
        // The basket on its back.
        ZombieKind::Lobber => {
            add(Torso, 0.12, 0.12, -0.32, 0.20);
            add(Torso, 0.35, 0.50, -0.44, 0.24);
        }
        _ => {}
    }
    let fist = matches!(kind, ZombieKind::Boxer | ZombieKind::Rammer);
    for (upper, fore, palm, fingers) in [(UpperL, ForeL, PalmL, FingersL), (UpperR, ForeR, PalmR, FingersR)] {
        add(upper, 0.0, 0.0, 0.0, 0.1);
        add(fore, 0.0, 0.0, 0.0, 0.08);
        // Where the tips of half-closed fingers are: towards the body from a hanging hand.
        let curl = if fingers == FingersL { -1.0 } else { 1.0 };
        if kind == ZombieKind::Lobber && palm == PalmR {
            // The one it throws with.
            add(palm, 0.0, -0.05, 0.02, 0.13);
            add(palm, 0.0, -0.18, 0.08, 0.15);
            add(fingers, 0.0, -0.05, 0.0, 0.11);
            add(fingers, 0.0, -0.27, 0.0, 0.09);
            add(palm, 0.0, -0.13, 0.32, 0.09);
            add(fingers, 0.19 * curl, -0.25, 0.0, 0.12);
            add(fingers, 0.05 * curl, -0.14, 0.20, 0.08);
            add(fingers, 0.05 * curl, -0.14, -0.24, 0.08);
        } else if kind == ZombieKind::Stitcher {
            add(palm, 0.0, -0.04, 0.0, 0.10);
            add(palm, 0.0, -0.16, 0.03, 0.12);
            add(palm, 0.0, -0.10, 0.27, 0.07);
            add(fingers, 0.0, 0.0, 0.0, 0.09);
            add(fingers, 0.0, -0.24, 0.0, 0.07);
            add(fingers, 0.17 * curl, -0.20, 0.0, 0.09);
            add(fingers, 0.05 * curl, -0.12, 0.17, 0.08);
            add(fingers, 0.05 * curl, -0.12, -0.21, 0.08);
        } else if fist {
            add(palm, 0.0, -0.09, 0.02, 0.17);
            add(fingers, 0.0, -0.05, 0.0, 0.16);
        } else {
            add(palm, 0.0, -0.02, 0.0, 0.07);
            add(palm, 0.0, -0.11, 0.0, 0.08);
            // The shuffler's right hand is the long one.
            let tip = if kind == ZombieKind::Shuffler && fingers == FingersR { -0.20 } else { -0.14 };
            add(fingers, 0.0, tip, 0.0, 0.05);
            // The knuckles: what a loose set of fingers sits on when it rears up.
            add(fingers, 0.0, 0.01, 0.0, 0.05);
        }
    }
    out
}

/// Joints of a samurai, parents first. The sword is a joint too, but it is placed by hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum H {
    Pelvis,
    ThighL,
    ShinL,
    FootL,
    ThighR,
    ShinR,
    FootR,
    Torso,
    Head,
    UpperL,
    ForeL,
    HandL,
    UpperR,
    ForeR,
    HandR,
    Scarf0,
    Scarf1,
    Scarf2,
    Sword,
}
pub const HN: usize = 19;

const SAMURAI: [(&str, [f32; 3]); HN] = [
    ("pelvis", [0.0, 0.8, 0.0]),
    ("thigh_l", [0.135, -0.1, 0.0]),
    ("shin_l", [0.035, -0.27, 0.0]),
    ("foot_l", [0.02, -0.26, 0.0]),
    ("thigh_r", [-0.135, -0.1, 0.0]),
    ("shin_r", [-0.035, -0.27, 0.0]),
    ("foot_r", [-0.02, -0.26, 0.0]),
    ("torso", [0.0, 0.0, 0.0]),
    ("head", [0.0, 0.35, 0.0]),
    ("upper_arm_l", [0.29, 0.28, 0.0]),
    ("forearm_l", [0.11, -0.18, 0.0]),
    ("hand_l", [0.055, -0.2, 0.0]),
    ("upper_arm_r", [-0.29, 0.28, 0.0]),
    ("forearm_r", [-0.11, -0.18, 0.0]),
    ("hand_r", [-0.055, -0.2, 0.0]),
    ("scarf_0", [0.0, 0.34, -0.19]),
    ("scarf_1", [0.0, -0.19, -0.08]),
    ("scarf_2", [0.0, -0.21, -0.05]),
    ("sword", [-0.461, 0.59, 0.02]),
];

pub struct HeroRig {
    pub offset: [Vec3; HN],
    pub mesh: [Option<MeshId>; HN],
    pub leg: [Limb; 2],
    pub arm: [Limb; 2],
    pub hip: f32,
    pub ankle: f32,
    /// Where the hilt sits in each hand's own frame.
    pub grip: [Vec3; 2],
    /// Outermost points of the helmet and crest, from the head joint.
    pub crest: Vec<Vec3>,
}

impl HeroRig {
    pub fn new(model: &Model) -> HeroRig {
        let nodes: [_; HN] = std::array::from_fn(|j| node(model, SAMURAI[j].0, SAMURAI[j].1));
        let offset = nodes.map(|n| n.0);
        let at = |j: H| offset[j as usize];
        let limb = |a: H, b: H, hinge| Limb::new(at(a), at(b), hinge);
        let hand = at(H::Pelvis) + at(H::Torso) + at(H::UpperR) + at(H::ForeR) + at(H::HandR);
        let right = at(H::Sword) - hand;
        HeroRig {
            offset,
            mesh: nodes.map(|n| n.1),
            leg: [limb(H::ShinL, H::FootL, Vec3::X), limb(H::ShinR, H::FootR, Vec3::X)],
            arm: [limb(H::ForeL, H::HandL, Vec3::NEG_X), limb(H::ForeR, H::HandR, Vec3::NEG_X)],
            hip: at(H::Pelvis).y,
            ankle: (at(H::Pelvis).y + at(H::ThighL).y + at(H::ShinL).y + at(H::FootL).y).max(0.05),
            grip: [v3(-right.x, right.y, right.z), right],
            crest: Vec::new(),
        }
    }
    pub fn at(&self, j: H) -> Vec3 {
        self.offset[j as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_model_still_has_a_skeleton() {
        for kind in [ZombieKind::Shuffler, ZombieKind::Sprinter, ZombieKind::Boxer] {
            let rig = ZombieRig::new(kind, &Model::default());
            assert!(rig.ankle > 0.1 && rig.leg[0].reach() > 0.5 && rig.arm[1].reach() > 0.4);
        }
        assert!(HeroRig::new(&Model::default()).grip[1].y < -0.05);
    }

    #[test]
    fn every_kind_has_a_place_of_its_own() {
        use ZombieKind::*;
        let kinds = [Shuffler, Sprinter, Boxer, Hugger, Drummer, Stitcher, Rammer, Lobber];
        assert_eq!(kinds.map(row), std::array::from_fn(|k| k));
        assert_eq!(kinds.len(), KINDS);
        assert!((0..JN).all(|j| (j >= ABOVE) == !part_of(j).any(Parts::LEGS)));
    }

    #[test]
    fn parents_come_first_and_hang_together() {
        for j in 0..JN {
            assert!(parent(j).is_none_or(|p| p < j));
        }
        assert_eq!(root_joint(Parts::ALL), J::Torso as usize);
        assert_eq!(root_joint(Parts::PALM_R.with(Parts::FINGERS_R)), J::PalmR as usize);
        assert_eq!(root_joint(Parts::FINGERS_R), J::FingersR as usize);
        assert_eq!(root_joint(Parts::LEGS), J::Pelvis as usize);
        assert_eq!(root_joint(Parts::LEG_R), J::ThighR as usize);
    }
}
