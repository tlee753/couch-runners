//! Shows the game's events one at a time, and glides the tokens between them.

use crate::game::{Event, Game};
use crate::tracks::FINISH;
use iced::time::{Duration, Instant};

pub const COLS: usize = 8;
pub const ROWS: usize = 4;
/// Distance between neighboring tiles, across and down, in board units.
pub const STEP: f32 = 112.0;

/// Spaces wind back and forth, from GO at the top left to the finish at the bottom left.
pub fn spot(i: usize) -> (f32, f32) {
    let (row, k) = (i / COLS, i % COLS);
    let col = if row % 2 == 1 { COLS - 1 - k } else { k };
    (60.0 + col as f32 * STEP, 56.0 + row as f32 * STEP)
}

/// Where a token is drawn: how far along the track, and nudged and shrunk to share a space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Token {
    along: f32,
    dx: f32,
    dy: f32,
    pub scale: f32,
}

impl Token {
    fn toward(self, to: Token, t: f32) -> Token {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Token {
            along: mix(self.along, to.along),
            dx: mix(self.dx, to.dx),
            dy: mix(self.dy, to.dy),
            scale: mix(self.scale, to.scale),
        }
    }

    /// Board position; between spaces, it follows the track around the corners.
    pub fn xy(self) -> (f32, f32) {
        let along = self.along.clamp(0.0, FINISH as f32);
        let (a, b) = (spot(along.floor() as usize), spot(along.ceil() as usize));
        let t = along.fract();
        (a.0 + (b.0 - a.0) * t + self.dx, a.1 + (b.1 - a.1) * t + self.dy)
    }
}

/// Racers sharing a space line up in a centered grid: 2 across, or 3 for five or more.
fn arrange(pos: &[i32]) -> Vec<Token> {
    let place = |(i, &p): (usize, &i32)| {
        let along = p as f32;
        let n = pos.iter().filter(|&&q| q == p).count();
        if n == 1 {
            // Leaves the space's icon showing.
            return Token { along, dx: 0.0, dy: -6.0, scale: 1.15 };
        }
        let k = pos[..i].iter().filter(|&&q| q == p).count();
        let (across, gap, scale) = if n > 4 { (3, 27.0, 0.52) } else { (2, 40.0, 0.76) };
        let (row, rows) = (k / across, n.div_ceil(across));
        let in_row = across.min(n - row * across);
        Token {
            along,
            dx: ((k % across) as f32 - (in_row - 1) as f32 / 2.0) * gap,
            dy: (row as f32 - (rows - 1) as f32 / 2.0) * gap,
            scale,
        }
    };
    pos.iter().enumerate().map(place).collect()
}

pub struct Playback {
    /// `seq` of the event on screen.
    shown: u64,
    since: Instant,
    /// When the next thing may happen.
    ready: Instant,
    glide: Duration,
    from: Vec<Token>,
    to: Vec<Token>,
}

impl Playback {
    /// Straight to how things stand, with nothing left to play.
    pub fn caught_up(game: &Game, now: Instant) -> Self {
        let to = game.race.as_ref().map_or(vec![], |r| arrange(&r.racers.iter().map(|r| r.pos).collect::<Vec<_>>()));
        Playback {
            shown: game.events.last().map_or(0, |e| e.seq),
            since: now,
            ready: now,
            glide: Duration::ZERO,
            from: to.clone(),
            to,
        }
    }

    pub fn event<'a>(&self, game: &'a Game) -> Option<&'a Event> {
        game.events.iter().find(|e| e.seq == self.shown)
    }

    fn next<'a>(&self, game: &'a Game) -> Option<&'a Event> {
        game.events.iter().find(|e| e.seq > self.shown)
    }

    /// Every event has been shown (though the last may still be moving).
    pub fn all_shown(&self, game: &Game) -> bool {
        self.next(game).is_none()
    }

    pub fn resting(&self, now: Instant) -> bool {
        now >= self.ready
    }

    /// Hold off whatever's next, with nothing new to show.
    pub fn wait(&mut self, now: Instant, pause: Duration) {
        self.ready = now + pause;
    }

    /// Put the next event up, if there is one.
    pub fn show_next(&mut self, game: &Game, now: Instant, pace: Duration) -> bool {
        let Some(e) = self.next(game) else { return false };
        let to = arrange(&e.racers.iter().map(|r| r.pos).collect::<Vec<_>>());
        // Set off from wherever they've got to, in case the last glide was cut short.
        let from = self.tokens(now);
        self.from = if from.len() == to.len() { from } else { to.clone() };
        self.to = to;
        self.shown = e.seq;
        self.since = now;
        self.ready = now + pace;
        self.glide = pace.mul_f32(0.65);
        true
    }

    pub fn tokens(&self, now: Instant) -> Vec<Token> {
        let t = if self.glide.is_zero() {
            1.0
        } else {
            (now.saturating_duration_since(self.since).as_secs_f32() / self.glide.as_secs_f32()).min(1.0)
        };
        let ease = t * t * (3.0 - 2.0 * t);
        self.from.iter().zip(&self.to).map(|(a, b)| a.toward(*b, ease)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_track_winds() {
        let at = |i| spot(i);
        assert_eq!(at(7).0, at(8).0);
        assert_eq!(at(0).0, at(31).0);
        assert!((1..32).all(|i| {
            let (a, b) = (at(i - 1), at(i));
            (a.0 - b.0).abs() + (a.1 - b.1).abs() == STEP
        }));
    }

    #[test]
    fn sharing_tokens_dont_stack() {
        for n in 2..=6 {
            let t = arrange(&vec![3; n]);
            for i in 0..n {
                for j in 0..i {
                    assert!(t[i].xy() != t[j].xy());
                }
                // Still on their own tile.
                assert!(t[i].dx.abs() + 22.0 * t[i].scale < 48.0 && t[i].dy.abs() + 22.0 * t[i].scale < 48.0);
            }
        }
    }
}
