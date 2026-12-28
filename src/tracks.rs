//! The four rooms, one per race.

use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(tag = "kind", content = "n", rename_all = "snake_case")]
pub enum Space {
    /// Score a point.
    Star,
    /// Blown this many spaces forward.
    Fan(i32),
    /// Slide this many spaces back.
    Spill(i32),
    /// Too comfy: miss your next turn.
    Cushion,
}
use Space::*;

pub struct Track {
    pub name: &'static str,
    pub blurb: &'static str,
    /// Position of the finish line. Racers start at 0.
    pub finish: i32,
    pub spaces: &'static [(i32, Space)],
    /// Points for 1st, 2nd and 3rd.
    pub points: [u32; 3],
}

impl Track {
    pub fn at(&self, pos: i32) -> Option<Space> {
        self.spaces.iter().find(|(p, _)| *p == pos).map(|(_, s)| *s)
    }
}

/// Every track is 32 tiles, counting GO (0) and the finish.
const FINISH: i32 = 31;

pub const TRACKS: [Track; 4] = [
    Track {
        name: "Living Room",
        blurb: "A gentle warm-up lap around the coffee table.",
        finish: FINISH,
        spaces: &[(6, Fan(3)), (10, Star), (13, Spill(3)), (16, Star), (19, Fan(2)), (22, Cushion), (27, Spill(4))],
        points: [5, 3, 1],
    },
    Track {
        name: "Kitchen",
        blurb: "Something shiny under the fridge. Mind the orange juice.",
        finish: FINISH,
        spaces: &[(5, Star), (8, Spill(3)), (11, Star), (14, Fan(4)), (17, Spill(4)), (23, Star), (27, Spill(5))],
        points: [6, 3, 1],
    },
    Track {
        name: "Laundry Room",
        blurb: "Warm towels to nap in, and a dryer vent at full blast.",
        finish: FINISH,
        spaces: &[(4, Cushion), (7, Fan(4)), (9, Star), (12, Cushion), (15, Fan(5)), (18, Star), (21, Cushion), (27, Spill(3))],
        points: [7, 4, 2],
    },
    Track {
        name: "Back Porch",
        blurb: "Windy, wet and worth the most.",
        finish: FINISH,
        spaces: &[(3, Fan(2)), (6, Spill(4)), (9, Star), (12, Fan(5)), (15, Spill(6)), (21, Fan(3)), (23, Cushion), (26, Star), (29, Spill(8))],
        points: [9, 5, 2],
    },
];
