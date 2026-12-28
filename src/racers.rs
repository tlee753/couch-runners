//! The cast. What each power *does* lives in `game.rs`; this is who they are
//! and what their card says.

use serde::{Deserialize, Serialize};

macro_rules! cast {
    ($($id:ident $emoji:literal $name:literal $power:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Kind { $($id),* }
        impl Kind {
            pub const ALL: &'static [Kind] = &[$(Kind::$id),*];
            pub fn name(self) -> &'static str { match self { $(Kind::$id => $name),* } }
            pub fn emoji(self) -> &'static str { match self { $(Kind::$id => $emoji),* } }
            pub fn power(self) -> &'static str { match self { $(Kind::$id => $power),* } }
        }
    };
}

cast! {
    DustBunny "🐇" "Dust Bunny" "Whenever you roll 4 or less, you pick up fluff: +1 to all your later rolls this race (up to +3).";
    RoboVac "🤖" "Robo Vac" "Score every star space you roll past, not just the one you stop on. +1 to your rolls.";
    LostSock "🧦" "Lost Sock" "Up to twice per race, before rolling, vanish and turn up on the space of the next racer ahead of you.";
    ThrowPillow "🛋️" "Throw Pillow" "Nothing can move you backward, and cushions don't make you nap. +1 to your rolls.";
    HouseCat "🐈" "House Cat" "Roll two dice and use the higher. If they match, you lose interest and stay put. Otherwise, +1.";
    WindUpDuck "🦆" "Wind-Up Duck" "Fully wound: +3 on your first turn, +2 on your second and +1 on your third.";
    HallClock "🕰️" "Hall Clock" "Never rolls. Move 5, then 5, then 6, then start over.";
    Houseplant "🪴" "Houseplant" "Instead of moving, you may soak it up: add this roll, plus 2 more, to your next one.";
    Popcorn "🍿" "Popcorn" "Pops on a 6: roll another die and add it. Keep going while it pops.";
    Moth "🦋" "Moth" "Drawn to the light: +1 to your roll for each racer ahead of you (up to +2).";
    Teapot "🫖" "Teapot" "Whistles whenever another racer moves on a roll of 1: you move 2.";
    RubberBand "🪢" "Rubber Band" "You may stretch for +3 to your roll. Your next roll gets -1, and you can't stretch on it.";
    StickyNote "📝" "Sticky Note" "When a racer's roll ends on your space or right next to it, you move 1 and they go back 2.";
    FridgeMagnet "🧲" "Fridge Magnet" "At the start of your turn, every racer up to 6 spaces ahead of you is pulled back 1. If you catch any, you move 1.";
    Doorstop "🚪" "Doorstop" "Racers can't get past you on a roll of 4 or less. They stop on your space, and you move 3.";
    JunkDrawer "🗃️" "Junk Drawer" "Rummage for something better: you may reroll up to twice each turn.";
    CouchPotato "🥔" "Couch Potato" "Up to twice per race, after rolling, you may get off the couch for +4.";
    SmokeDetector "🚨" "Smoke Detector" "BEEP! The first time each other racer gets within 6 spaces of the finish, you move 2.";
    LuckyPenny "🪙" "Lucky Penny" "Call odd or even before you roll. If you're right, +2.";
    PaperPlane "🛩️" "Paper Plane" "Fans and spills both carry you forward, 2 spaces further than they say.";
    SnowGlobe "🔮" "Snow Globe" "Whenever anyone moves on a roll of 3, the room shakes: the leader (if it's not you) goes back 2 and you move 1.";
    Toaster "🍞" "Toaster" "Every third turn you pop up: move 9 instead of rolling.";
    WelcomeMat "👋" "Welcome Mat" "Whenever a racer rolls past you, move 2.";
    PiggyBank "🐖" "Piggy Bank" "Whenever another racer stops on a star, you score a point too and move 3.";
}

impl Kind {
    /// Strays don't score, so racers whose powers earn points don't turn up as strays.
    pub fn can_be_stray(self) -> bool {
        use Kind::*;
        !matches!(self, RoboVac | PiggyBank)
    }

    /// Wins compared to an even share, from the `balance` test. Bots draft by it.
    /// Racers that also earn points along the way are bumped up a little.
    pub fn strength(self) -> f64 {
        use Kind::*;
        match self {
            HallClock => 1.64,
            Toaster => 1.59,
            WelcomeMat => 1.49,
            ThrowPillow => 1.39,
            CouchPotato => 1.20,
            DustBunny => 1.18,
            HouseCat => 1.17,
            RubberBand => 1.09,
            JunkDrawer => 1.02,
            Moth | Teapot => 0.99,
            Doorstop => 0.98,
            SnowGlobe => 0.94,
            FridgeMagnet => 0.90,
            LostSock => 0.84,
            StickyNote => 0.83,
            PiggyBank | RoboVac => 1.0,
            Popcorn => 0.80,
            PaperPlane => 0.79,
            LuckyPenny => 0.71,
            SmokeDetector => 0.68,
            Houseplant => 0.67,
            WindUpDuck => 0.58,
        }
    }
}
