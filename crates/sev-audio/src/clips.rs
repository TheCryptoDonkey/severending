//! The recorded clips. Written by tools/build.py: change the recipes, not this file.

use crate::bank::{Clip, Drum, Loop};
use crate::Sfx;

macro_rules! clip {
    ($name:literal, $frames:literal) => {
        Clip {
            name: $name,
            ogg: include_bytes!(concat!("../assets/clips/", $name, ".ogg")),
            frames: $frames,
            half: false,
        }
    };
}

/// Stored at half the rate.
macro_rules! half {
    ($name:literal, $frames:literal) => {
        Clip {
            half: true,
            ..clip!($name, $frames)
        }
    };
}

/// Every variant of an effect; empty where it is still synthesised.
#[rustfmt::skip]
pub fn sfx(s: Sfx) -> &'static [Clip] {
    match s {
        Sfx::Swing => const { &[
            clip!("swing_1", 11789),
            clip!("swing_2", 12480),
            clip!("swing_3", 12480),
            clip!("swing_4", 12480),
            clip!("swing_5", 12480),
            clip!("swing_6", 11795),
        ] },
        Sfx::SwingHeavy => const { &[
            clip!("swingheavy_1", 18720),
            clip!("swingheavy_2", 19360),
            clip!("swingheavy_3", 18720),
            clip!("swingheavy_4", 18720),
        ] },
        Sfx::Spin => const { &[
            clip!("spin_1", 27840),
            clip!("spin_2", 27840),
            clip!("spin_3", 27840),
        ] },
        Sfx::Clack => const { &[
            clip!("clack_1", 9696),
            clip!("clack_2", 9696),
            clip!("clack_3", 9696),
            clip!("clack_4", 9696),
            clip!("clack_5", 9696),
            clip!("clack_6", 9696),
        ] },
        Sfx::Bat => const { &[
            clip!("bat_1", 10064),
            clip!("bat_2", 7004),
            clip!("bat_3", 9600),
            clip!("bat_4", 10560),
            clip!("bat_5", 10560),
            clip!("bat_6", 10560),
        ] },
        Sfx::Whiff => const { &[
            clip!("whiff_1", 7680),
            clip!("whiff_2", 7680),
            clip!("whiff_3", 7680),
            clip!("whiff_4", 7680),
        ] },
        Sfx::Jump => const { &[
            clip!("jump_1", 10320),
            clip!("jump_2", 10320),
            clip!("jump_3", 10320),
        ] },
        Sfx::Land => const { &[
            clip!("land_1", 9600),
            clip!("land_2", 9600),
            clip!("land_3", 9600),
            clip!("land_4", 9600),
        ] },
        Sfx::Roll => const { &[
            clip!("roll_1", 22560),
            clip!("roll_2", 22560),
            clip!("roll_3", 22560),
        ] },
        Sfx::Snag => const { &[
            clip!("snag_1", 14858),
            clip!("snag_2", 14880),
            clip!("snag_3", 14880),
        ] },
        Sfx::Groan => const { &[
            clip!("groan_1", 40320),
            clip!("groan_2", 32520),
            clip!("groan_3", 41280),
            clip!("groan_4", 33425),
            clip!("groan_5", 42240),
        ] },
        Sfx::GloveTap => const { &[
            clip!("glovetap_1", 15840),
            clip!("glovetap_2", 15840),
            clip!("glovetap_3", 15840),
        ] },
        Sfx::Punch => const { &[
            clip!("punch_1", 9600),
            clip!("punch_2", 9600),
            clip!("punch_3", 9600),
            clip!("punch_4", 9600),
        ] },
        Sfx::Kick => const { &[
            clip!("kick_1", 11520),
            clip!("kick_2", 11520),
            clip!("kick_3", 11520),
        ] },
        Sfx::Snap => const { &[
            clip!("snap_1", 10752),
            clip!("snap_2", 10752),
            clip!("snap_3", 10752),
        ] },
        Sfx::Boing => const { &[
            clip!("boing_1", 17412),
            clip!("boing_2", 26400),
            clip!("boing_3", 13864),
        ] },
        Sfx::Scuttle => const { &[
            clip!("scuttle_1", 17424),
            clip!("scuttle_2", 16307),
            clip!("scuttle_3", 17329),
            clip!("scuttle_4", 16904),
        ] },
        Sfx::Hurt => const { &[
            clip!("hurt_1", 17760),
            clip!("hurt_2", 17760),
            clip!("hurt_3", 17760),
            clip!("hurt_4", 15068),
        ] },
        Sfx::Dodge => const { &[
            clip!("dodge_1", 12960),
            clip!("dodge_2", 12960),
            clip!("dodge_3", 12960),
        ] },
        Sfx::Rescued => const { &[
            clip!("rescued_1", 69120),
        ] },
        Sfx::Arrive => const { &[
            clip!("arrive_1", 25920),
            clip!("arrive_2", 25920),
            clip!("arrive_3", 25920),
        ] },
        Sfx::BellOpen => const { &[
            clip!("bellopen_1", 153600),
        ] },
        Sfx::BellCross => const { &[
            clip!("bellcross_1", 57600),
            clip!("bellcross_2", 57600),
        ] },
        Sfx::BellDone => const { &[
            clip!("belldone_1", 143040),
        ] },
        Sfx::Tick => const { &[
            clip!("tick_1", 5760),
        ] },
        Sfx::Go => const { &[
            clip!("go_1", 52800),
        ] },
        Sfx::GameOver => const { &[
            clip!("gameover_1", 108000),
        ] },
        Sfx::UiTap => const { &[
            clip!("uitap_1", 5760),
            clip!("uitap_2", 5760),
        ] },
        Sfx::UiBack => const { &[
            clip!("uiback_1", 6720),
            clip!("uiback_2", 6720),
        ] },
        Sfx::UiReady => const { &[
            clip!("uiready_1", 33120),
        ] },
        Sfx::StepSoft => const { &[
            clip!("stepsoft_1", 5280),
            clip!("stepsoft_2", 5280),
            clip!("stepsoft_3", 5280),
            clip!("stepsoft_4", 5280),
            clip!("stepsoft_5", 5280),
            clip!("stepsoft_6", 5280),
        ] },
        Sfx::Slice => const { &[
            clip!("slice_1", 14496),
            clip!("slice_2", 14496),
            clip!("slice_3", 14496),
            clip!("slice_4", 14496),
            clip!("slice_5", 14496),
            clip!("slice_6", 14496),
        ] },
        Sfx::Snick => const { &[
            clip!("snick_1", 5808),
            clip!("snick_2", 5808),
            clip!("snick_3", 5808),
            clip!("snick_4", 5808),
            clip!("snick_5", 5808),
            clip!("snick_6", 5808),
        ] },
        Sfx::Moan => const { &[
            clip!("moan_1", 55200),
            clip!("moan_2", 57600),
            clip!("moan_3", 52800),
            clip!("moan_4", 30738),
            clip!("moan_5", 60000),
            clip!("moan_6", 30983),
        ] },
        Sfx::Yelp => const { &[
            clip!("yelp_1", 9494),
            clip!("yelp_2", 20160),
            clip!("yelp_3", 11531),
            clip!("yelp_4", 20160),
            clip!("yelp_5", 10456),
            clip!("yelp_6", 24000),
        ] },
        Sfx::StallCrack => const { &[
            clip!("stallcrack_1", 33600),
            clip!("stallcrack_2", 33600),
            clip!("stallcrack_3", 25197),
        ] },
        Sfx::StallCrash => const { &[
            clip!("stallcrash_1", 52320),
            clip!("stallcrash_2", 45583),
            clip!("stallcrash_3", 52320),
        ] },
        Sfx::StallHeave => const { &[
            clip!("stallheave_1", 49920),
            clip!("stallheave_2", 49920),
            clip!("stallheave_3", 49920),
        ] },
        Sfx::DrumCall => const { &[
            clip!("drumcall_1", 105600),
        ] },
        Sfx::NightBell => const { &[
            clip!("nightbell_1", 249600),
        ] },
        Sfx::Sigh => const { &[
            clip!("sigh_1", 95040),
        ] },
        Sfx::LanternLit => const { &[
            clip!("lanternlit_1", 74160),
            clip!("lanternlit_2", 74160),
            clip!("lanternlit_3", 74160),
        ] },
        Sfx::HugMmm => const { &[
            clip!("hugmmm_1", 29760),
            clip!("hugmmm_2", 27840),
            clip!("hugmmm_3", 34560),
            clip!("hugmmm_4", 26400),
            clip!("hugmmm_5", 31680),
            clip!("hugmmm_6", 32640),
        ] },
        Sfx::HugAww => const { &[
            clip!("hugaww_1", 28913),
            clip!("hugaww_2", 23497),
            clip!("hugaww_3", 37440),
        ] },
        Sfx::PickUp => const { &[
            clip!("pickup_1", 16320),
            clip!("pickup_2", 16320),
            clip!("pickup_3", 16320),
            clip!("pickup_4", 16320),
            clip!("pickup_5", 16320),
            clip!("pickup_6", 16320),
        ] },
        Sfx::Join => const { &[
            clip!("join_1", 28320),
            clip!("join_2", 28320),
            clip!("join_3", 28320),
            clip!("join_4", 28320),
            clip!("join_5", 28320),
            clip!("join_6", 28320),
        ] },
        Sfx::DrumHup => const { &[
            clip!("drumhup_1", 9600),
            clip!("drumhup_2", 14400),
            clip!("drumhup_3", 10560),
            clip!("drumhup_4", 11007),
            clip!("drumhup_5", 10080),
            clip!("drumhup_6", 15360),
        ] },
        Sfx::DrumPulse => const { &[
            clip!("drumpulse_1", 26400),
            clip!("drumpulse_2", 26400),
            clip!("drumpulse_3", 26400),
            clip!("drumpulse_4", 26400),
            clip!("drumpulse_5", 26400),
            clip!("drumpulse_6", 26400),
        ] },
        Sfx::Thump => const { &[
            clip!("drumthump_1", 21600),
            clip!("drumthump_2", 21600),
            clip!("drumthump_3", 21600),
        ] },
        Sfx::RollWet => const { &[
            clip!("rollwet_1", 23040),
            clip!("rollwet_2", 23040),
            clip!("rollwet_3", 23040),
            clip!("rollwet_4", 23040),
            clip!("rollwet_5", 23040),
            clip!("rollwet_6", 23040),
        ] },
        Sfx::SlideWet => const { &[
            clip!("slidewet_1", 26880),
            clip!("slidewet_2", 26880),
            clip!("slidewet_3", 26880),
        ] },
        Sfx::SplashSmall => const { &[
            clip!("splashsmall_1", 24000),
            clip!("splashsmall_2", 11565),
            clip!("splashsmall_3", 10011),
            clip!("splashsmall_4", 17858),
            clip!("splashsmall_5", 18458),
            clip!("splashsmall_6", 24000),
        ] },
        Sfx::SplashBig => const { &[
            clip!("splashbig_1", 54579),
            clip!("splashbig_2", 57600),
            clip!("splashbig_3", 57600),
        ] },
        Sfx::ClimbOut => const { &[
            clip!("climbout_1", 55178),
            clip!("climbout_2", 62685),
            clip!("climbout_3", 65750),
        ] },
        Sfx::SteamHiss => const { &[
            clip!("steamhiss_1", 100887),
            clip!("steamhiss_2", 100887),
            clip!("steamhiss_3", 100887),
        ] },
        Sfx::TrainHorn => const { &[
            clip!("trainhorn_1", 81600),
            clip!("trainhorn_2", 70740),
            clip!("trainhorn_3", 113813),
        ] },
        Sfx::Beam => const { &[
            clip!("beam_1", 52800),
            clip!("beam_2", 52800),
            clip!("beam_3", 52800),
        ] },
        Sfx::Bonk => const { &[
            clip!("bonk_1", 21600),
            clip!("bonk_2", 21600),
            clip!("bonk_3", 19935),
        ] },
        Sfx::Overboard => const { &[
            clip!("overboard_1", 62400),
            clip!("overboard_2", 55200),
            clip!("overboard_3", 72000),
        ] },
        Sfx::LampPass => const { &[
            clip!("lamppass_1", 15840),
            clip!("lamppass_2", 15840),
            clip!("lamppass_3", 15840),
            clip!("lamppass_4", 15840),
            clip!("lamppass_5", 15840),
            clip!("lamppass_6", 15840),
        ] },
        Sfx::StepSnow => const { &[
            clip!("stepsnow_1", 16320),
            clip!("stepsnow_2", 16320),
            clip!("stepsnow_3", 16320),
            clip!("stepsnow_4", 16320),
            clip!("stepsnow_5", 16320),
            clip!("stepsnow_6", 16320),
        ] },
        Sfx::StepPath => const { &[
            clip!("steppath_1", 8160),
            clip!("steppath_2", 8160),
            clip!("steppath_3", 8160),
            clip!("steppath_4", 8160),
            clip!("steppath_5", 8160),
            clip!("steppath_6", 8160),
        ] },
        Sfx::SlideSnow => const { &[
            clip!("slidesnow_1", 34773),
            clip!("slidesnow_2", 34001),
            clip!("slidesnow_3", 34306),
        ] },
        Sfx::BellStruck => const { &[
            half!("bellstruck_1", 220800),
            half!("bellstruck_2", 220800),
            half!("bellstruck_3", 220800),
        ] },
        Sfx::BellWave => const { &[
            half!("bellwave_1", 91200),
            half!("bellwave_2", 91200),
            half!("bellwave_3", 91200),
        ] },
        _ => &[],
    }
}

#[rustfmt::skip]
pub fn drum(d: Drum) -> &'static [Clip] {
    match d {
        Drum::Odaiko => const { &[
            clip!("odaiko_1", 52800),
            clip!("odaiko_2", 52800),
            clip!("odaiko_3", 52800),
        ] },
        Drum::Chu => const { &[
            clip!("chu_1", 26400),
            clip!("chu_2", 26400),
            clip!("chu_3", 26400),
        ] },
        Drum::Shime => const { &[
            clip!("shime_1", 10560),
            clip!("shime_2", 10560),
            clip!("shime_3", 10560),
        ] },
        Drum::Rim => const { &[
            clip!("rim_1", 5760),
            clip!("rim_2", 5760),
        ] },
        Drum::BlockHi => const { &[
            clip!("blockhi_1", 6720),
            clip!("blockhi_2", 6720),
        ] },
        Drum::BlockLo => const { &[
            clip!("blocklo_1", 7680),
            clip!("blocklo_2", 7680),
        ] },
        Drum::Heart => const { &[
            clip!("heart_1", 19200),
            clip!("heart_2", 19200),
        ] },
        Drum::Kane => const { &[
            clip!("kane_1", 20867),
        ] },
        Drum::Chiki => const { &[
            clip!("chiki_1", 4800),
            clip!("chiki_2", 4800),
        ] },
        Drum::TokHi => const { &[
            clip!("tokhi_1", 6720),
            clip!("tokhi_2", 6720),
            clip!("tokhi_3", 6720),
        ] },
        Drum::TokLo => const { &[
            clip!("toklo_1", 10560),
            clip!("toklo_2", 10560),
            clip!("toklo_3", 10560),
        ] },
    }
}

#[rustfmt::skip]
pub const KOTO: &[(i32, Clip)] = &[
    (47, clip!("koto_47", 105600)),
    (49, clip!("koto_49", 105600)),
    (51, clip!("koto_51", 105600)),
    (54, clip!("koto_54", 105600)),
    (56, clip!("koto_56", 105600)),
    (59, clip!("koto_59", 105600)),
    (61, clip!("koto_61", 105600)),
    (63, clip!("koto_63", 105600)),
    (66, clip!("koto_66", 105600)),
    (68, clip!("koto_68", 105600)),
    (71, clip!("koto_71", 105600)),
    (73, clip!("koto_73", 105600)),
    (75, clip!("koto_75", 105600)),
    (78, clip!("koto_78", 105600)),
    (80, clip!("koto_80", 105600)),
    (83, clip!("koto_83", 76437)),
];

#[rustfmt::skip]
pub const SHAMISEN: &[(i32, Clip)] = &[
    (50, clip!("shamisen_50", 40800)),
    (52, clip!("shamisen_52", 40800)),
    (54, clip!("shamisen_54", 40800)),
    (55, clip!("shamisen_55", 40800)),
    (57, clip!("shamisen_57", 40800)),
    (59, clip!("shamisen_59", 40800)),
    (61, clip!("shamisen_61", 40800)),
    (62, clip!("shamisen_62", 40800)),
    (64, clip!("shamisen_64", 40800)),
    (66, clip!("shamisen_66", 40800)),
    (67, clip!("shamisen_67", 40800)),
    (69, clip!("shamisen_69", 40800)),
    (71, clip!("shamisen_71", 40800)),
    (73, clip!("shamisen_73", 40800)),
    (74, clip!("shamisen_74", 40800)),
    (76, clip!("shamisen_76", 40800)),
];

#[rustfmt::skip]
pub const FLUTE: &[(i32, Clip)] = &[
    (65, clip!("flute_65", 100800)),
    (68, clip!("flute_68", 100800)),
    (70, clip!("flute_70", 100800)),
    (72, clip!("flute_72", 100800)),
    (74, clip!("flute_74", 100800)),
    (76, clip!("flute_76", 100800)),
    (78, clip!("flute_78", 100800)),
    (80, clip!("flute_80", 100800)),
    (82, clip!("flute_82", 100800)),
    (84, clip!("flute_84", 100800)),
    (86, clip!("flute_86", 100800)),
    (88, clip!("flute_88", 100800)),
];

pub const BELL_LO: Clip = clip!("bell_lo_1", 76800);

pub const BELL_HI: Clip = clip!("bell_hi_1", 67200);

#[rustfmt::skip]
pub const MARIMBA: &[(i32, Clip)] = &[
    (41, half!("marimba_41", 86400)),
    (48, half!("marimba_48", 86400)),
    (55, half!("marimba_55", 86400)),
    (59, half!("marimba_59", 86400)),
    (65, half!("marimba_65", 86400)),
    (72, half!("marimba_72", 86400)),
    (79, half!("marimba_79", 51566)),
    (83, half!("marimba_83", 43562)),
    (89, half!("marimba_89", 45774)),
    (96, half!("marimba_96", 47298)),
];

#[rustfmt::skip]
pub const FIDDLE: &[(i32, Clip)] = &[
    (55, half!("fiddle_55", 100800)),
    (60, half!("fiddle_60", 100800)),
    (64, half!("fiddle_64", 100800)),
    (69, half!("fiddle_69", 100800)),
    (72, half!("fiddle_72", 100800)),
    (76, half!("fiddle_76", 100800)),
    (81, half!("fiddle_81", 100800)),
    (84, half!("fiddle_84", 100800)),
];

#[rustfmt::skip]
pub const CHIME: &[(i32, Clip)] = &[
    (74, clip!("chime_74", 86400)),
    (78, clip!("chime_78", 86400)),
    (81, clip!("chime_81", 86400)),
    (84, clip!("chime_84", 86400)),
    (88, clip!("chime_88", 86400)),
    (92, clip!("chime_92", 86400)),
    (96, clip!("chime_96", 86400)),
];

#[rustfmt::skip]
pub const LOWFLUTE: &[(i32, Clip)] = &[
    (53, half!("lowflute_53", 105600)),
    (57, half!("lowflute_57", 105600)),
    (60, half!("lowflute_60", 105600)),
    (64, half!("lowflute_64", 105600)),
    (67, half!("lowflute_67", 105600)),
    (71, half!("lowflute_71", 105600)),
    (74, half!("lowflute_74", 105600)),
];

#[rustfmt::skip]
pub const FAIR: &[Loop] = &[
    Loop { clip: clip!("fair_water_1", 1080000), tail: 72000 },
    Loop { clip: clip!("fair_insects_1", 888000), tail: 72000 },
    Loop { clip: clip!("fair_wind_1", 1272000), tail: 72000 },
];

#[rustfmt::skip]
pub const BATH_ROOM: Loop = Loop { clip: half!("bath_room_1", 1922400), tail: 2400 };

#[rustfmt::skip]
pub const TRAIN_RAILS: Loop = Loop { clip: half!("train_rails_1", 1922400), tail: 2400 };

#[rustfmt::skip]
pub const SNOW_WIND: Loop = Loop { clip: half!("snow_wind_1", 1922400), tail: 2400 };
