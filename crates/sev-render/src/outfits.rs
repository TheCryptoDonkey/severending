//! The zombies' outfits, from `art/characters/outfits.json`: for each kind three outfits of three colours, the first being
//! what the models are painted in. The shader multiplies a cloth corner by its colour over the first one's.

/// Kinds in the order the stage counts them.
const KINDS: [&str; 8] = [
    "shuffler", "sprinter", "boxer", "hugger", "drummer", "stitcher", "rammer", "lobber",
];
pub(crate) const SLOTS: usize = KINDS.len() * 9;

const FILE: &str = include_str!("../../../art/characters/outfits.json");

/// Row `kind * 9 + outfit * 3 + slot`. A kind the file does not have keeps its colours.
pub(crate) fn table() -> [[f32; 4]; SLOTS] {
    let mut out = [[1.0; 4]; SLOTS];
    for (k, name) in KINDS.iter().enumerate() {
        let Some(at) = FILE.find(&format!("\"{name}\"")) else {
            continue;
        };
        let numbers: Vec<f32> = FILE[at + name.len() + 2..]
            .split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .filter_map(|n| n.parse().ok())
            .take(27)
            .collect();
        if numbers.len() < 27 {
            continue;
        }
        for outfit in 0..3 {
            for slot in 0..3 {
                for c in 0..3 {
                    let first = numbers[slot * 3 + c].max(1e-3);
                    out[k * 9 + outfit * 3 + slot][c] = numbers[outfit * 9 + slot * 3 + c] / first;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_outfit_is_the_painted_one_and_the_others_differ() {
        let t = table();
        for kind in 0..KINDS.len() {
            assert!(t[kind * 9..kind * 9 + 3].iter().all(|c| *c == [1.0; 4]));
            for outfit in 1..3 {
                let row = &t[kind * 9 + outfit * 3..kind * 9 + outfit * 3 + 3];
                assert!(row.iter().any(|c| *c != [1.0; 4]), "{kind} {outfit}");
                assert!(row.iter().flatten().all(|c| c.is_finite() && *c < 20.0));
            }
        }
    }
}
