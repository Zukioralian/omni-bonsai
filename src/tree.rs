//! A growth trace in cells relative to the root. Neither viewport nor styling
//! affects the random stream, so a resize only needs to project the same prefix.

use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Wood(&'static str),
    Leaf(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub x: i32,
    pub y: i32,
    pub mark: Mark,
    pub light: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Species {
    #[default]
    Bonsai,
    Sakura,
    Pine,
    Maple,
    Willow,
}

impl Species {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "bonsai" => Self::Bonsai,
            "sakura" => Self::Sakura,
            "pine" => Self::Pine,
            "maple" => Self::Maple,
            "willow" => Self::Willow,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Season {
    Spring,
    #[default]
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "spring" => Self::Spring,
            "summer" => Self::Summer,
            "autumn" | "fall" => Self::Autumn,
            "winter" => Self::Winter,
            _ => return None,
        })
    }
}

/// Growth shape. Percentages are relative to the classic tree, so the
/// defaults reproduce the 0.1.0 trace for a given seed exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub species: Species,
    pub height: i32,
    pub crown: i32,
    pub lean: i32,
}

impl Default for Shape {
    fn default() -> Self {
        Self { species: Species::Bonsai, height: 100, crown: 100, lean: 0 }
    }
}

struct Shoot {
    x: i32,
    y: i32,
}

struct Tree<'a> {
    state: u64,
    multiplier: i32,
    life: i32,
    shape: Shape,
    trace: &'a mut Vec<Step>,
}

impl Tree<'_> {
    // SplitMix64: a fixed stream, including for seed zero.
    fn roll(&mut self, sides: u32) -> i32 {
        self.state = self.state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) % u64::from(sides)) as i32
    }

    fn wood(&mut self, at: &Shoot, shape: &'static str) {
        let light = self.roll(2) == 0;
        self.trace.push(Step {
            x: at.x,
            y: at.y,
            mark: Mark::Wood(shape),
            light,
        });
    }

    // Start each spray at the tip, then fan out into shorter, ragged rows.
    fn foliage(&mut self, tip: &Shoot) {
        let species = self.shape.species;
        let mut radius = 3 + self.roll(4) + self.multiplier / 5;
        // Pine pads are wide and flat, sakura and maple crowns fuller,
        // willow sprays smaller because the strands carry the shape.
        radius += match species {
            Species::Pine | Species::Maple => 2,
            Species::Sakura => 1,
            Species::Willow => 0,
            Species::Bonsai => 0,
        };
        radius = (radius * self.shape.crown / 100).max(1);
        let skew = self.roll(3) - 1;
        let rows: &[i32] = match species {
            Species::Pine => &[0, 1, -1],
            Species::Willow => &[0, 1, -1, 2],
            _ => &[0, 1, -1, 2, -2, 3],
        };
        for &dy in rows {
            let width = radius - dy.abs() - self.roll(2);
            for i in 0..=2 * width {
                let dx = if i % 2 == 0 { i / 2 } else { -(i + 1) / 2 };
                let thin = if species == Species::Pine { 3 } else { 1 };
                if i > 0 && self.roll(10) < thin + dy.abs() {
                    continue;
                }
                let light = self.roll(6) < 2 + dy;
                let leaf = self.roll(1 << 30) as u32;
                self.trace.push(Step {
                    x: tip.x + dx + dy * skew,
                    y: (tip.y + dy).max(1),
                    mark: Mark::Leaf(leaf),
                    light,
                });
            }
        }
        if species == Species::Willow {
            // Hanging strands below the spray.
            let mut dx = -radius;
            while dx <= radius {
                let length = 3 + self.roll(6);
                for drop in 1..=length {
                    if self.roll(10) < 1 {
                        continue;
                    }
                    let leaf = self.roll(1 << 30) as u32;
                    self.trace.push(Step {
                        x: tip.x + dx + drop / 3,
                        y: (tip.y - drop).max(1),
                        mark: Mark::Leaf(leaf),
                        light: drop % 2 == 0,
                    });
                }
                dx += 2;
            }
        }
    }

    fn branch(&mut self, root: &Shoot, side: i32, length: i32) {
        let mut tip = Shoot {
            x: root.x,
            y: root.y,
        };
        for i in 0..length {
            // Willow branches arc down, pine branches run level.
            let rise = match (self.shape.species, self.roll(10)) {
                (Species::Willow, 0..=3) if tip.y > 3 => -1,
                (Species::Willow, 9) => 1,
                (Species::Pine, 0) if tip.y > 3 => -1,
                (Species::Pine, 1) => 1,
                (_, 0) if tip.y > 3 => -1,
                (_, 1..=3) => 1,
                _ => 0,
            };
            tip.y += rise;
            tip.x += side * if rise == 0 && self.roll(3) == 0 { 2 } else { 1 };
            // The tip is the outermost cell, not the start of the glyph.
            match rise * side {
                1 => self.wood(&tip, "/"),
                -1 => self.wood(&tip, "\\"),
                _ if side < 0 => self.wood(&tip, "\\_"),
                _ => self.wood(
                    &Shoot {
                        x: tip.x - 1,
                        y: tip.y,
                    },
                    "_/",
                ),
            }
            if i == length / 2 && length >= 10 && self.roll(2) == 0 {
                let fork = Shoot {
                    x: tip.x,
                    y: tip.y + 1,
                };
                self.wood(&fork, "/|");
                self.branch(&fork, side, length / 3);
            }
        }
        self.foliage(&tip);
    }

    fn spacing(&mut self) -> i32 {
        // Default multiplier 5 keeps the old 2..5 spacing.
        ((2 + self.roll(3)) * 5 / self.multiplier.max(1)).max(1)
    }

    fn trunk(&mut self) {
        let mut tip = Shoot { x: 0, y: 0 };
        let height = (((self.life * 3 / 8).clamp(3, 90) + self.roll(5))
            * self.shape.height
            / 100)
            .clamp(3, 180);
        let mut side = 2 * self.roll(2) - 1;
        let mut next = self.spacing();
        let mut lean = self.roll(3) - 1;
        self.wood(&tip, "/~");
        while tip.y < height {
            if self.roll(3) == 0 {
                lean = self.roll(3) - 1;
            }
            let mut dx = if self.roll(2) == 0 {
                lean
            } else {
                self.roll(3) - 1
            };
            // Requested lean bends the trunk without touching the
            // random stream of the classic tree.
            if self.shape.lean != 0 && self.roll(10) < self.shape.lean.abs() {
                dx += self.shape.lean.signum();
            }
            tip.x += dx;
            tip.y += 1;
            self.wood(
                &tip,
                match dx {
                    -1 => "\\|",
                    0 => "/|\\",
                    _ => "|/",
                },
            );
            if self.roll(3) != 0 {
                tip.x += self.roll(3) - 1;
                self.wood(&tip, "/~");
            }
            if tip.y == next && tip.y < height - 1 {
                let length = ((height - tip.y + 2 + self.roll(6)) * self.shape.crown / 100)
                    .max(2);
                self.branch(&tip, side, length);
                side = -side;
                next += self.spacing();
            }
            if tip.y == height * 2 / 3 && self.roll(3) != 0 {
                let mut fork = Shoot { x: tip.x, y: tip.y };
                while fork.y < height {
                    fork.x += side * self.roll(2);
                    fork.y += 1;
                    self.wood(&fork, if side < 0 { "\\|" } else { "|/" });
                }
                self.foliage(&fork);
            }
        }
        self.foliage(&tip);
    }
}

pub fn grow(seed: u64, multiplier: i32, life: i32, shape: Shape, trace: &mut Vec<Step>) {
    trace.clear();
    Tree { state: seed, multiplier, life, shape, trace }.trunk();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_including_leaf_choices_after_reusing_storage() {
        let mut first = Vec::new();
        let mut replay = Vec::new();
        for seed in [0, 1, 42, u64::MAX] {
            grow(seed, 5, 32, Shape::default(), &mut first);
            grow(!seed, 5, 32, Shape::default(), &mut replay);
            assert_ne!(first, replay);
            grow(seed, 5, 32, Shape::default(), &mut replay);
            assert_eq!(first, replay);
        }
    }

    #[test]
    fn multiplier_and_life_change_growth() {
        let mut small = Vec::new();
        let mut big = Vec::new();
        grow(42, 1, 1, Shape::default(), &mut small);
        grow(42, 20, 200, Shape::default(), &mut big);
        assert!(big.len() > small.len() * 4, "{} vs {}", big.len(), small.len());
        assert!(small.iter().all(|s| s.y >= 0));
    }

    #[test]
    fn wood_always_attaches_to_existing_growth() {
        let mut trace = Vec::new();
        for seed in 0..128 {
            grow(seed, 5, 32, Shape::default(), &mut trace);
            let mut cells = std::collections::HashSet::from([(0, 0)]);
            for step in &trace {
                if let Mark::Wood(shape) = step.mark {
                    let end = step.x + shape.len() as i32;
                    assert!(
                        (step.x - 1..=end)
                            .any(|x| (step.y - 1..=step.y + 1).any(|y| cells.contains(&(x, y)))),
                        "seed {seed}: {step:?}"
                    );
                    cells.extend((step.x..end).map(|x| (x, step.y)));
                }
            }
        }
    }

    #[test]
    fn species_and_shape_are_deterministic_and_distinct() {
        let mut traces = Vec::new();
        for species in [
            Species::Bonsai,
            Species::Sakura,
            Species::Pine,
            Species::Maple,
            Species::Willow,
        ] {
            let shape = Shape { species, ..Shape::default() };
            let mut trace = Vec::new();
            grow(42, 5, 32, shape, &mut trace);
            let mut replay = Vec::new();
            grow(42, 5, 32, shape, &mut replay);
            assert_eq!(trace, replay, "{species:?}");
            assert!(trace.iter().all(|s| s.y >= 0));
            traces.push(trace);
        }
        for i in 0..traces.len() {
            for j in i + 1..traces.len() {
                assert_ne!(traces[i], traces[j], "{i} vs {j}");
            }
        }
        // Height, crown, and lean each move the tree.
        let base = &traces[0];
        for shape in [
            Shape { height: 160, ..Shape::default() },
            Shape { crown: 160, ..Shape::default() },
            Shape { lean: 8, ..Shape::default() },
        ] {
            let mut trace = Vec::new();
            grow(42, 5, 32, shape, &mut trace);
            assert_ne!(&trace, base, "{shape:?}");
        }
        let mut tall = Vec::new();
        grow(42, 5, 32, Shape { height: 200, ..Shape::default() }, &mut tall);
        let top = |t: &[Step]| t.iter().map(|s| s.y).max().unwrap();
        assert!(top(&tall) > top(base));
    }

    #[test]
    fn branches_reach_both_sides_and_never_grow_under_the_root() {
        let mut trace = Vec::new();
        let mut total = 0;
        for seed in 0..1024 {
            grow(seed, 5, 32, Shape::default(), &mut trace);
            assert_eq!((trace[0].x, trace[0].y), (0, 0));
            assert!(trace.iter().all(|s| s.y >= 0));
            for side in [-1, 1] {
                assert!(
                    trace
                        .iter()
                        .any(|s| matches!(s.mark, Mark::Leaf(_)) && s.x * side > 0),
                    "seed {seed}"
                );
            }
            total += trace.len();
        }
        println!("1024 seeds, {total} steps");
    }
}
