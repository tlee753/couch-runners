//! Game state and rules: you against bots. Anything illegal is refused with a
//! human-readable error.

use crate::racers::Kind;
use crate::tracks::{Space, TRACKS, Track};
use rand::Rng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

pub const MAX_OPPONENTS: usize = 5;
/// How many player colors there are; the UI decides what they look like.
pub const COLORS: usize = 8;
const BOT_NAMES: [&str; 10] =
    ["Nana", "Biscuit", "Uncle Lou", "Pepper", "Gus", "Marge", "Pickles", "Otis", "Dot", "Waffles"];
/// Each player drafts one racer per race.
pub const TEAM: usize = TRACKS.len();
/// Strays join until this many racers are on the track.
const MIN_FIELD: usize = 4;
/// Junk Drawer's rerolls per turn.
const REROLLS: u8 = 2;
/// A race that somehow drags on is called off after this many turns.
const MAX_TURNS: u32 = 400;
const KEEP_EVENTS: usize = 80;

type R = Result<(), String>;

fn err<T>(msg: &str) -> Result<T, String> {
    Err(msg.to_string())
}

fn d6() -> i32 {
    rand::rng().random_range(1..=6)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Player {
    pub name: String,
    /// Index into the UI's player colors.
    pub color: usize,
    pub human: bool,
    pub score: u32,
    pub wins: u32,
    pub team: Vec<Kind>,
    pub used: Vec<Kind>,
    /// Secret pick for the coming race.
    pick: Option<Kind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// Snake draft; `step` counts picks made.
    Draft { step: usize },
    /// Everyone secretly picks who to send out.
    Lineup,
    Race,
    Results,
    GameOver,
}

/// Something the racer whose turn it is can choose to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opt {
    // Before rolling
    Roll,
    Jump,
    Odd,
    Even,
    // After rolling
    Keep,
    Reroll,
    Soak,
    Stretch,
    GetUp,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Racer {
    pub kind: Kind,
    /// None for a stray.
    pub owner: Option<usize>,
    pub pos: i32,
    /// 1 for first across the line, and so on.
    pub place: Option<usize>,
    pub napping: bool,
    /// Turns taken this race.
    turns: i32,
    /// Fluff (Dust Bunny).
    pub fluff: i32,
    /// Added to the next roll (Houseplant, Rubber Band).
    pub carry: i32,
    /// Uses of a power that runs out (Lost Sock, Couch Potato).
    uses: u8,
    /// Racers this one has already beeped at (Smoke Detector).
    beeped: Vec<usize>,
}

impl Racer {
    /// About to miss a turn. Once home, there are none left to miss.
    pub fn asleep(&self) -> bool {
        self.napping && self.place.is_none()
    }
}

#[derive(Serialize, Deserialize)]
pub struct Race {
    /// In turn order.
    pub racers: Vec<Racer>,
    pub current: usize,
    /// The roll waiting for a decision.
    pub die: Option<i32>,
    /// Lucky Penny's call: true for odd.
    call: Option<bool>,
    /// Rerolls taken this turn (Junk Drawer).
    rerolls: u8,
    turns: u32,
    /// Points won in this race, by player: stars as they're reached, places at the end.
    pub awarded: Vec<u32>,
}

/// One thing that happened, for the screen to play back in order. It carries how
/// things stood at that moment, so nothing on screen gets ahead of the playback.
#[derive(Clone, Serialize, Deserialize)]
pub struct Event {
    pub seq: u64,
    pub text: String,
    /// The racer it's about.
    pub racer: Option<usize>,
    pub die: Option<i32>,
    /// Who it moved: (racer, from, to).
    pub moves: Vec<(usize, i32, i32)>,
    /// Which turn of the race it's part of (0 before the first), and whose.
    pub turn: u32,
    pub mover: usize,
    pub racers: Vec<Racer>,
    /// By player.
    pub scores: Vec<u32>,
}

#[derive(Serialize, Deserialize)]
pub struct Game {
    pub players: Vec<Player>,
    pub phase: Phase,
    /// 0-based; also the index into `TRACKS`.
    pub race_no: usize,
    /// Racers on offer in the draft.
    pub market: Vec<Kind>,
    /// Racers nobody drafted, shuffled; strays come from here.
    leftovers: Vec<Kind>,
    pub race: Option<Race>,
    pub events: Vec<Event>,
    seq: u64,
}

impl Game {
    /// Sit you down with some bots, in random seats, and start the draft.
    pub fn new(name: &str, color: usize, opponents: usize) -> Self {
        let mut rng = rand::rng();
        let player = |name: &str, color, human| Player {
            name: name.to_string(),
            color,
            human,
            score: 0,
            wins: 0,
            team: vec![],
            used: vec![],
            pick: None,
        };
        let mut names = BOT_NAMES.to_vec();
        names.retain(|n| !n.eq_ignore_ascii_case(name));
        names.shuffle(&mut rng);
        let mut players = vec![player(name, color, true)];
        let colors = (0..COLORS).filter(|&c| c != color);
        players.extend(names.iter().zip(colors).take(opponents.clamp(1, MAX_OPPONENTS)).map(|(n, c)| player(n, c, false)));
        players.shuffle(&mut rng);

        let mut deck = Kind::ALL.to_vec();
        deck.shuffle(&mut rng);
        // A few extra, so even the last pick is a choice (except with 6 players).
        let leftovers = deck.split_off((players.len() * TEAM + 3).min(deck.len()));
        deck.sort_by_key(|k| *k as usize);
        Game {
            players,
            phase: Phase::Draft { step: 0 },
            race_no: 0,
            market: deck,
            leftovers,
            race: None,
            events: vec![],
            seq: 0,
        }
    }

    pub fn me(&self) -> usize {
        self.players.iter().position(|p| p.human).expect("you have a seat")
    }

    pub fn track(&self) -> &'static Track {
        &TRACKS[self.race_no.min(TRACKS.len() - 1)]
    }

    fn race(&self) -> &Race {
        self.race.as_ref().expect("a race is on")
    }

    fn race_mut(&mut self) -> &mut Race {
        self.race.as_mut().expect("a race is on")
    }

    /// Whether a bot (or a stray) has the next move.
    pub fn bot_is_up(&self) -> bool {
        match self.phase {
            Phase::Draft { .. } => self.drafter() != Some(self.me()),
            Phase::Race => self.race().racers[self.race().current].owner != Some(self.me()),
            _ => false,
        }
    }

    // ------------------------------------------------------- draft and lineup

    /// Whose pick it is: there and back again, so the last to pick goes twice.
    pub fn drafter(&self) -> Option<usize> {
        let Phase::Draft { step } = self.phase else { return None };
        let n = self.players.len();
        let (round, k) = (step / n, step % n);
        Some(if round.is_multiple_of(2) { k } else { n - 1 - k })
    }

    /// Your draft pick.
    pub fn draft(&mut self, racer: Kind) -> R {
        if self.drafter() != Some(self.me()) {
            return err("It's not your pick");
        }
        self.draft_for(self.me(), racer)
    }

    fn draft_for(&mut self, p: usize, racer: Kind) -> R {
        let Phase::Draft { step } = self.phase else { return err("The draft is over") };
        let Some(i) = self.market.iter().position(|&k| k == racer) else {
            return err("That racer is taken");
        };
        self.market.remove(i);
        self.players[p].team.push(racer);
        if step + 1 < self.players.len() * TEAM {
            self.phase = Phase::Draft { step: step + 1 };
        } else {
            self.leftovers.append(&mut self.market);
            self.leftovers.retain(|k| k.can_be_stray());
            self.leftovers.shuffle(&mut rand::rng());
            self.phase = Phase::Lineup;
        }
        Ok(())
    }

    /// A player's racers that haven't run yet.
    pub fn available(&self, p: usize) -> Vec<Kind> {
        let pl = &self.players[p];
        pl.team.iter().copied().filter(|k| !pl.used.contains(k)).collect()
    }

    /// Send out your racer. The bots pick without looking, and the race starts.
    pub fn pick(&mut self, racer: Kind) -> R {
        if self.phase != Phase::Lineup {
            return err("You can't pick a racer right now");
        }
        let me = self.me();
        if !self.available(me).contains(&racer) {
            return err("That racer isn't available");
        }
        for p in 0..self.players.len() {
            let k = if p == me { racer } else { self.bot_pick(p) };
            self.players[p].pick = Some(k);
        }
        self.start_race();
        Ok(())
    }

    fn start_race(&mut self) {
        let mut field: Vec<(Option<usize>, Kind)> = vec![];
        for (i, p) in self.players.iter_mut().enumerate() {
            let k = p.pick.take().expect("everyone picked");
            p.used.push(k);
            field.push((Some(i), k));
        }
        // Lowest score goes first; ties in random order.
        field.shuffle(&mut rand::rng());
        field.sort_by_key(|(o, _)| self.players[o.unwrap()].score);
        while field.len() < MIN_FIELD {
            let Some(k) = self.leftovers.pop() else { break };
            field.push((None, k));
        }
        let racers = field
            .into_iter()
            .map(|(owner, kind)| Racer {
                kind,
                owner,
                pos: 0,
                place: None,
                napping: false,
                turns: 0,
                fluff: 0,
                carry: 0,
                uses: 0,
                beeped: vec![],
            })
            .collect();
        self.race = Some(Race {
            racers,
            current: 0,
            die: None,
            call: None,
            rerolls: 0,
            turns: 0,
            awarded: vec![0; self.players.len()],
        });
        self.phase = Phase::Race;
        self.events.clear();
        self.event(None, None, format!("On your marks! Race {}: the {}.", self.race_no + 1, self.track().name));
        self.begin_turn(0);
    }

    // ------------------------------------------------------------------- race

    fn event(&mut self, racer: Option<usize>, die: Option<i32>, text: String) {
        self.seq += 1;
        let race = self.race.as_ref().expect("a race is on");
        let moves = self.events.last().map_or(vec![], |last| {
            let steps = last.racers.iter().zip(&race.racers).enumerate();
            steps.filter(|(_, (a, b))| a.pos != b.pos).map(|(i, (a, b))| (i, a.pos, b.pos)).collect()
        });
        self.events.push(Event {
            seq: self.seq,
            text,
            racer,
            die,
            moves,
            turn: race.turns,
            mover: race.current,
            racers: race.racers.clone(),
            scores: self.players.iter().map(|p| p.score).collect(),
        });
        if self.events.len() > KEEP_EVENTS {
            self.events.remove(0);
        }
    }

    /// The racer of this kind, if it's still running.
    fn find(&self, kind: Kind) -> Option<usize> {
        self.race().racers.iter().position(|r| r.kind == kind && r.place.is_none())
    }

    fn label(&self, i: usize) -> &'static str {
        self.race().racers[i].kind.name()
    }

    fn running(&self, i: usize) -> bool {
        self.race().racers[i].place.is_none()
    }

    /// Points won mid-race. Strays don't score.
    fn score(&mut self, i: usize, n: u32) {
        if let Some(p) = self.race().racers[i].owner {
            self.players[p].score += n;
            self.race_mut().awarded[p] += n;
        }
    }

    /// Put a racer somewhere: handles the start, the finish and Smoke Detector.
    fn place_at(&mut self, i: usize, to: i32) {
        let finish = self.track().finish;
        let race = self.race_mut();
        let next_place = race.racers.iter().filter(|r| r.place.is_some()).count() + 1;
        let r = &mut race.racers[i];
        r.pos = to.clamp(0, finish);
        if r.pos == finish {
            r.place = Some(next_place);
        }
    }

    /// Follow-ups to a racer having moved, once its event is out.
    fn moved(&mut self, i: usize) {
        if !self.running(i) {
            let place = self.race().racers[i].place.unwrap();
            let text = format!("{} crosses the line {}!", self.label(i), ordinal(place));
            self.event(Some(i), None, text);
        }
        if self.race().racers[i].pos >= self.track().finish - 6
            && let Some(d) = self.find(Kind::SmokeDetector)
            && d != i
            && !self.race().racers[d].beeped.contains(&i)
        {
            self.race_mut().racers[d].beeped.push(i);
            let who = self.label(i);
            self.shove(d, 2, &format!("BEEP! Smoke Detector spots {who} near the finish and moves 2."));
        }
    }

    /// Move a racer by a power or a space (not its own roll).
    fn shove(&mut self, i: usize, by: i32, text: &str) {
        if !self.running(i) || by == 0 {
            return;
        }
        if by < 0 && self.race().racers[i].kind == Kind::ThrowPillow {
            self.event(Some(i), None, "Throw Pillow won't budge.".into());
            return;
        }
        let to = self.race().racers[i].pos + by;
        self.place_at(i, to);
        self.event(Some(i), None, text.to_string());
        self.moved(i);
    }

    /// Start turns from racer `i` onward until someone has a choice to make.
    fn begin_turn(&mut self, mut i: usize) {
        let n = self.race().racers.len();
        loop {
            let race = self.race_mut();
            if race.racers[i].place.is_some() {
                i = (i + 1) % n;
                continue;
            }
            race.turns += 1;
            race.current = i;
            race.die = None;
            race.call = None;
            race.rerolls = 0;
            if race.racers[i].napping {
                let text = format!("{} naps through a turn. Zzz.", self.label(i));
                self.event(Some(i), None, text);
                // Still asleep in that event; awake from the next one on.
                self.race_mut().racers[i].napping = false;
                i = (i + 1) % n;
                continue;
            }
            break;
        }
        if self.race().racers[i].kind == Kind::FridgeMagnet {
            let at = self.race().racers[i].pos;
            let mut caught = false;
            for j in 0..n {
                if self.running(j) && (1..=6).contains(&(self.race().racers[j].pos - at)) {
                    let text = format!("Fridge Magnet tugs {} back 1.", self.label(j));
                    self.shove(j, -1, &text);
                    caught = true;
                }
            }
            if caught {
                self.shove(i, 1, "Fridge Magnet slides forward 1.");
                // It can cross the line this way, before its turn.
                if !self.running(i) && !self.check_race_over() {
                    self.begin_turn((i + 1) % n);
                }
            }
        }
    }

    /// The nearest racer ahead of `i`, for Lost Sock.
    fn next_ahead(&self, i: usize) -> Option<usize> {
        let rs = &self.race().racers;
        (0..rs.len())
            .filter(|&j| rs[j].place.is_none() && rs[j].pos > rs[i].pos)
            .min_by_key(|&j| rs[j].pos)
    }

    /// Moves without rolling this turn, and how far.
    fn fixed_move(&self, i: usize) -> Option<i32> {
        let r = &self.race().racers[i];
        match r.kind {
            Kind::HallClock => Some(if r.turns % 3 == 2 { 6 } else { 5 }),
            Kind::Toaster if r.turns % 3 == 2 => Some(9),
            _ => None,
        }
    }

    /// What the current racer can do right now.
    pub fn options(&self) -> Vec<Opt> {
        if self.phase != Phase::Race {
            return vec![];
        }
        let race = self.race();
        let i = race.current;
        let r = &race.racers[i];
        if race.die.is_none() {
            return match r.kind {
                Kind::LuckyPenny => vec![Opt::Odd, Opt::Even],
                Kind::LostSock if r.uses < 2 && self.next_ahead(i).is_some() => vec![Opt::Roll, Opt::Jump],
                _ => vec![Opt::Roll],
            };
        }
        let mut v = vec![Opt::Keep];
        match r.kind {
            Kind::JunkDrawer if race.rerolls < REROLLS => v.push(Opt::Reroll),
            Kind::Houseplant if r.carry == 0 => v.push(Opt::Soak),
            Kind::RubberBand if r.carry == 0 => v.push(Opt::Stretch),
            Kind::CouchPotato if r.uses < 2 => v.push(Opt::GetUp),
            _ => {}
        }
        v
    }

    /// How far you'll go this turn, if you don't get to roll.
    pub fn my_fixed_move(&self) -> Option<i32> {
        if self.phase != Phase::Race || self.bot_is_up() {
            return None;
        }
        self.fixed_move(self.race().current)
    }

    /// Your choice on your turn.
    pub fn choose(&mut self, opt: Opt) -> R {
        if self.phase != Phase::Race || self.bot_is_up() {
            return err("It's not your turn");
        }
        self.act(opt)
    }

    fn act(&mut self, opt: Opt) -> R {
        if !self.options().contains(&opt) {
            return err("You can't do that right now");
        }
        let i = self.race().current;
        let who = self.label(i);
        match opt {
            Opt::Jump => {
                let j = self.next_ahead(i).expect("checked by options");
                let to = self.race().racers[j].pos;
                self.race_mut().racers[i].uses += 1;
                self.place_at(i, to);
                let text = format!("Lost Sock vanishes… and turns up next to {}!", self.label(j));
                self.event(Some(i), None, text);
                self.moved(i);
                self.check_race_over();
            }
            Opt::Roll | Opt::Odd | Opt::Even => {
                if opt != Opt::Roll {
                    self.race_mut().call = Some(opt == Opt::Odd);
                }
                match self.fixed_move(i) {
                    Some(n) => {
                        let text = match self.race().racers[i].kind {
                            Kind::Toaster => format!("Ding! Toaster pops up and flies {n}."),
                            _ => format!("Tick, tock: {who} moves {n}."),
                        };
                        self.event(Some(i), None, text);
                        self.advance(i, n, None);
                    }
                    None => self.roll(i),
                }
            }
            Opt::Reroll => {
                self.race_mut().rerolls += 1;
                self.event(Some(i), None, format!("{who} rummages for a better roll."));
                self.roll(i);
            }
            Opt::Soak => {
                let die = self.race().die.unwrap();
                self.race_mut().racers[i].carry = die + 2;
                self.event(Some(i), None, format!("Houseplant soaks it up: +{} next turn.", die + 2));
                self.end_turn(i);
            }
            Opt::Keep | Opt::Stretch | Opt::GetUp => {
                let bonus = match opt {
                    Opt::Stretch => 3,
                    Opt::GetUp => 4,
                    _ => 0,
                };
                if opt == Opt::GetUp {
                    self.race_mut().racers[i].uses += 1;
                }
                let die = self.race().die.unwrap();
                self.commit(i, die, bonus);
                if opt == Opt::Stretch {
                    self.race_mut().racers[i].carry = -1;
                }
            }
        }
        Ok(())
    }

    fn roll(&mut self, i: usize) {
        let who = self.label(i);
        let (die, text) = if self.race().racers[i].kind == Kind::HouseCat {
            let (a, b) = (d6(), d6());
            if a == b {
                (0, format!("House Cat rolls {a} and {b}, and loses interest."))
            } else {
                (a.max(b), format!("House Cat rolls {a} and {b}."))
            }
        } else {
            let d = d6();
            match self.race().call {
                Some(odd) => {
                    let call = if odd { "odd" } else { "even" };
                    let verdict = if odd == (d % 2 == 1) { "Called it!" } else { "Wrong." };
                    (d, format!("{who} calls {call} and rolls a {d}. {verdict}"))
                }
                None => (d, format!("{who} rolls a {d}.")),
            }
        };
        self.race_mut().die = Some(die);
        self.event(Some(i), Some(die), text);
        // Nothing to decide: just go.
        if self.options() == [Opt::Keep] {
            self.commit(i, die, 0);
        }
    }

    /// The roll stands. Add it all up and move.
    fn commit(&mut self, i: usize, die: i32, extra: i32) {
        let ahead = {
            let rs = &self.race().racers;
            rs.iter().filter(|r| r.pos > rs[i].pos).count() as i32
        };
        let call = self.race().call;
        let r = &mut self.race_mut().racers[i];
        // Everything added to the roll, and why.
        let mut adds = vec![
            (extra, if r.kind == Kind::CouchPotato { "for getting up" } else { "stretch" }),
            (std::mem::take(&mut r.carry), if r.kind == Kind::Houseplant { "soaked up" } else { "snapping back" }),
        ];
        let mut pops = vec![];
        match r.kind {
            Kind::DustBunny => {
                adds.push((r.fluff, "fluff"));
                if die <= 4 {
                    r.fluff = (r.fluff + 1).min(3);
                }
            }
            Kind::RoboVac | Kind::ThrowPillow => adds.push((1, "from its power")),
            Kind::HouseCat if die > 0 => adds.push((1, "from its power")),
            Kind::WindUpDuck => adds.push(((3 - r.turns).max(0), "wound up")),
            Kind::Moth => adds.push((ahead.min(2), "for racers ahead")),
            Kind::LuckyPenny if call == Some(die % 2 == 1) => adds.push((2, "for the right call")),
            Kind::Popcorn => {
                let mut last = die;
                while last == 6 {
                    last = d6();
                    pops.push(last);
                }
            }
            _ => {}
        }
        for p in pops {
            adds.push((p, "popped"));
            self.event(Some(i), Some(p), format!("Pop! Popcorn adds a {p}."));
        }
        adds.retain(|&(n, _)| n != 0);
        let total = (die + adds.iter().map(|&(n, _)| n).sum::<i32>()).max(0);
        if !adds.is_empty() {
            let sum: String =
                adds.iter().map(|(n, why)| format!(" {} {} {why}", if *n > 0 { "+" } else { "−" }, n.abs())).collect();
            self.event(Some(i), None, format!("Rolled {die}{sum} = {total}."));
        }
        self.advance(i, total, Some(die));
    }

    /// A racer's own move: passing, landing, then what the roll sets off.
    fn advance(&mut self, i: usize, total: i32, die: Option<i32>) {
        let from = self.race().racers[i].pos;
        let mut to = (from + total).min(self.track().finish);
        if let Some(d) = self.find(Kind::Doorstop)
            && d != i
            && die.is_some_and(|d| d <= 4)
        {
            let at = self.race().racers[d].pos;
            if from < at && at < to {
                to = at;
                self.event(Some(d), None, format!("Doorstop blocks {}: no passing on a 4 or less.", self.label(i)));
            }
        }
        let held = to < (from + total).min(self.track().finish);
        if to != from {
            self.place_at(i, to);
            let text = format!("{} runs {}.", self.label(i), plural(to - from, "space"));
            self.event(Some(i), None, text);
            if self.race().racers[i].kind == Kind::RoboVac {
                let n = (from + 1..to).filter(|&p| self.track().at(p) == Some(Space::Star)).count();
                if n > 0 {
                    self.score(i, n as u32);
                    self.event(Some(i), None, format!("Vroom! Robo Vac sucks up {}.", plural(n as i32, "star")));
                }
            }
            if let Some(m) = self.find(Kind::WelcomeMat)
                && m != i
                && (from + 1..to).contains(&self.race().racers[m].pos)
            {
                self.shove(m, 2, &format!("{} wipes its feet: Welcome Mat moves 2.", self.label(i)));
            }
            self.moved(i);
            self.land(i);
        }
        if held && let Some(d) = self.find(Kind::Doorstop) {
            self.shove(d, 3, "Doorstop stopped someone, so it scoots ahead 3.");
        }
        // Powers that listen for rolls.
        if let Some(d) = die {
            if d == 1
                && let Some(t) = self.find(Kind::Teapot)
                && t != i
            {
                self.shove(t, 2, "A 1 was rolled: Teapot whistles and moves 2.");
            }
            if d == 3 && let Some(g) = self.find(Kind::SnowGlobe) {
                self.shake(g);
            }
        }
        self.end_turn(i);
    }

    /// The space (and any Sticky Note) a racer's own move ended on.
    fn land(&mut self, i: usize) {
        if !self.running(i) {
            return;
        }
        let (who, pos, kind) = (self.label(i), self.race().racers[i].pos, self.race().racers[i].kind);
        if let Some(s) = self.find(Kind::StickyNote)
            && s != i
            && (self.race().racers[s].pos - pos).abs() <= 1
        {
            self.shove(s, 1, &format!("Sticky Note catches {who} and moves 1."));
            self.shove(i, -2, &format!("{who} peels loose and goes back 2."));
            if self.race().racers[i].pos != pos {
                return;
            }
        }
        let plane = kind == Kind::PaperPlane;
        match self.track().at(pos) {
            Some(Space::Star) => {
                self.score(i, 1);
                let pts = if self.race().racers[i].owner.is_some() { ": 1 point" } else { "" };
                self.event(Some(i), None, format!("{who} stops on a star{pts}!"));
                if let Some(pig) = self.find(Kind::PiggyBank)
                    && pig != i
                {
                    self.score(pig, 1);
                    self.shove(pig, 3, "Clink! Piggy Bank scores a point too and trots ahead 3.");
                }
            }
            Some(Space::Fan(n) | Space::Spill(n)) if plane => {
                self.shove(i, n + 2, &format!("Paper Plane catches the air and glides {}!", n + 2));
            }
            Some(Space::Fan(n)) => self.shove(i, n, &format!("Whoosh! The fan blows {who} forward {n}.")),
            Some(Space::Spill(n)) => self.shove(i, -n, &format!("Splat! {who} slides back {n}.")),
            Some(Space::Cushion) if kind != Kind::ThrowPillow => {
                self.race_mut().racers[i].napping = true;
                self.event(Some(i), None, format!("{who} sinks into a cushion: no turn next time."));
            }
            _ => {}
        }
    }

    /// Snow Globe: whoever's in front goes back 2, and the globe moves 1.
    fn shake(&mut self, globe: usize) {
        let rs = &self.race().racers;
        let first = (0..rs.len()).filter(|&j| rs[j].place.is_none()).max_by_key(|&j| rs[j].pos);
        if let Some(j) = first
            && j != globe
        {
            self.shove(j, -2, &format!("A 3 was rolled: Snow Globe shakes the leader, {}, back 2.", self.label(j)));
        }
        self.shove(globe, 1, "Snow Globe slides ahead 1.");
    }

    fn end_turn(&mut self, i: usize) {
        self.race_mut().racers[i].turns += 1;
        if !self.check_race_over() {
            let n = self.race().racers.len();
            self.begin_turn((i + 1) % n);
        }
    }

    /// The race ends once three are home, or only one is still running.
    fn check_race_over(&mut self) -> bool {
        let race = self.race();
        let home = race.racers.iter().filter(|r| r.place.is_some()).count();
        if home < 3 && home + 1 < race.racers.len() && race.turns < MAX_TURNS {
            return false;
        }
        let points = self.track().points;
        let results: Vec<(usize, usize)> =
            race.racers.iter().filter_map(|r| Some((r.owner?, r.place?))).collect();
        for (p, place) in results {
            let pts = points.get(place - 1).copied().unwrap_or(0);
            self.players[p].score += pts;
            self.race_mut().awarded[p] += pts;
            if place == 1 {
                self.players[p].wins += 1;
            }
        }
        self.event(None, None, "And that's the race!".into());
        self.phase = Phase::Results;
        true
    }

    /// On from the results screen.
    pub fn next(&mut self) -> R {
        if self.phase != Phase::Results {
            return err("The race isn't over");
        }
        self.race = None;
        self.events.clear();
        if self.race_no + 1 < TRACKS.len() {
            self.race_no += 1;
            self.phase = Phase::Lineup;
        } else {
            self.phase = Phase::GameOver;
        }
        Ok(())
    }

    // -------------------------------------------------------- bots and strays

    /// Make one move for the bot (or stray) whose turn it is.
    pub fn bot_move(&mut self) {
        if !self.bot_is_up() {
            return;
        }
        let done = match self.phase {
            Phase::Draft { .. } => {
                let k = best(&self.market, |k| k.strength() + rand::rng().random_range(0.0..0.5));
                self.draft_for(self.drafter().expect("drafting"), k)
            }
            _ => self.act(self.auto_opt()),
        };
        done.expect("bots play legal moves");
    }

    /// Who a bot sends out. Later rooms pay more, so it leans toward saving its best.
    fn bot_pick(&self, p: usize) -> Kind {
        let lean = (self.race_no + 1) as f64 / TEAM as f64 - 0.5;
        best(&self.available(p), |k| k.strength() * lean + rand::rng().random_range(0.0..0.3))
    }

    /// Roughly how good it is for racer `i` to move `by`, counting the space it stops on.
    fn outlook(&self, i: usize, by: i32) -> i32 {
        let to = (self.race().racers[i].pos + by).min(self.track().finish);
        to + match self.track().at(to) {
            Some(Space::Star) if self.race().racers[i].owner.is_some() => 2,
            Some(Space::Fan(n)) => n,
            Some(Space::Spill(n)) => -n,
            Some(Space::Cushion) => -4,
            _ => 0,
        }
    }

    fn auto_opt(&self) -> Opt {
        let opts = self.options();
        let race = self.race();
        let i = race.current;
        let has = |o| opts.contains(&o);
        let Some(die) = race.die else {
            let gap = self.next_ahead(i).map_or(0, |j| race.racers[j].pos - race.racers[i].pos);
            return if has(Opt::Jump) && gap >= 5 {
                Opt::Jump
            } else if has(Opt::Odd) {
                if rand::rng().random_bool(0.5) { Opt::Odd } else { Opt::Even }
            } else {
                Opt::Roll
            };
        };
        let (pos, keep) = (race.racers[i].pos, self.outlook(i, die));
        if pos + die >= self.track().finish {
            Opt::Keep
        } else if has(Opt::Reroll) && keep - pos <= 4 - race.rerolls as i32 {
            Opt::Reroll
        } else if has(Opt::GetUp) && self.outlook(i, die + 4) > keep + 1 {
            Opt::GetUp
        } else if has(Opt::Stretch) && self.outlook(i, die + 3) > keep + 1 {
            Opt::Stretch
        } else if has(Opt::Soak) {
            Opt::Soak
        } else {
            Opt::Keep
        }
    }
}

fn best(of: &[Kind], mut worth: impl FnMut(Kind) -> f64) -> Kind {
    let scored = of.iter().map(|&k| (worth(k), k));
    scored.max_by(|a, b| a.0.total_cmp(&b.0)).expect("something to pick from").1
}

/// (rank, seat) for everyone, best first. Race wins break ties.
pub fn standings(players: &[Player]) -> Vec<(usize, usize)> {
    let key = |i: usize| (players[i].score, players[i].wins);
    let mut order: Vec<usize> = (0..players.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(key(i)));
    order.iter().map(|&i| (1 + order.iter().filter(|&&j| key(j) > key(i)).count(), i)).collect()
}

fn plural(n: i32, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

pub fn ordinal(n: usize) -> String {
    match n {
        1 => "first".into(),
        2 => "second".into(),
        3 => "third".into(),
        n => format!("{n}th"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::seq::IndexedRandom;
    use std::collections::HashMap;

    /// One racer per player, on the first track, ready to go. Yours is the first.
    fn race_of(kinds: &[Kind]) -> Game {
        let mut g = Game::new("P", 0, kinds.len() - 1);
        g.players.sort_by_key(|p| !p.human);
        for (p, &k) in g.players.iter_mut().zip(kinds) {
            p.team = vec![k];
            p.pick = Some(k);
        }
        g.start_race();
        let race = g.race.as_mut().unwrap();
        race.racers.sort_by_key(|r| r.owner);
        race.current = 0;
        g
    }

    fn at(g: &mut Game, i: usize, pos: i32) {
        g.race_mut().racers[i].pos = pos;
    }

    fn pos(g: &Game, i: usize) -> i32 {
        g.race().racers[i].pos
    }

    /// Whole games, with you picking random legal moves.
    #[test]
    fn random_games_finish() {
        let mut rng = rand::rng();
        for game_no in 0..400 {
            let n = 1 + game_no % 5;
            let mut g = Game::new("P", game_no % COLORS, n);
            assert_eq!(g.players.len(), n + 1);
            let mut steps = 0;
            while g.phase != Phase::GameOver {
                steps += 1;
                assert!(steps < 20_000, "game {game_no} did not finish");
                if g.bot_is_up() {
                    assert!(g.choose(Opt::Roll).is_err());
                    g.bot_move();
                } else {
                    match g.phase {
                        Phase::Draft { .. } => g.draft(*g.market.choose(&mut rng).unwrap()),
                        Phase::Lineup => g.pick(*g.available(g.me()).choose(&mut rng).unwrap()),
                        Phase::Race => g.choose(*g.options().choose(&mut rng).unwrap()),
                        _ => g.next(),
                    }
                    .unwrap();
                }
                if let Some(r) = &g.race {
                    assert!(r.racers.len() >= MIN_FIELD);
                    assert!(r.turns < MAX_TURNS, "race dragged on");
                    for x in &r.racers {
                        assert!((0..=g.track().finish).contains(&x.pos));
                        assert_eq!(x.place.is_some(), x.pos == g.track().finish);
                    }
                }
                if steps % 40 == 0 {
                    // A save round-trips at any point.
                    g = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
                }
            }
            assert!(g.players.iter().all(|p| p.team.len() == TEAM && p.used.len() == TEAM));
        }
    }

    #[test]
    fn ties_share_a_rank() {
        let mut g = Game::new("P", 0, 3);
        for (p, (score, wins)) in g.players.iter_mut().zip([(5, 1), (9, 0), (5, 1), (5, 2)]) {
            (p.score, p.wins) = (score, wins);
        }
        assert_eq!(standings(&g.players), [(1, 1), (2, 3), (3, 0), (3, 2)]);
    }

    #[test]
    fn junk_drawer_rerolls_twice_a_turn() {
        let mut g = race_of(&[Kind::JunkDrawer, Kind::ThrowPillow, Kind::Moth, Kind::LostSock]);
        g.act(Opt::Roll).unwrap();
        g.act(Opt::Reroll).unwrap();
        assert_eq!(g.race().current, 0);
        // The second reroll stands: nothing left to decide.
        g.act(Opt::Reroll).unwrap();
        assert_eq!(g.race().current, 1);
        // Nobody else gets to.
        g.race_mut().die = Some(1);
        assert_eq!(g.options(), [Opt::Keep]);
    }

    #[test]
    fn couch_potato_gets_up_twice_a_race() {
        let mut g = race_of(&[Kind::CouchPotato, Kind::Moth, Kind::ThrowPillow, Kind::LostSock]);
        for want in [5, 10] {
            g.race_mut().current = 0;
            g.race_mut().die = Some(1);
            g.act(Opt::GetUp).unwrap();
            assert_eq!(pos(&g, 0), want);
        }
        g.race_mut().current = 0;
        g.race_mut().die = Some(1);
        assert_eq!(g.options(), [Opt::Keep]);
    }

    #[test]
    fn stars_score_and_count_toward_the_race() {
        // Spaces 10 and 16 in the living room are stars.
        let mut g = race_of(&[Kind::HallClock, Kind::PiggyBank, Kind::RoboVac, Kind::Moth]);
        g.advance(0, 10, None);
        assert_eq!(g.players.iter().map(|p| p.score).collect::<Vec<_>>(), [1, 1, 0, 0]);
        assert_eq!(pos(&g, 1), 3);
        // Robo Vac scores the ones it passes too, but Piggy Bank only hears stops.
        g.advance(2, 17, None);
        assert_eq!(g.players.iter().map(|p| p.score).collect::<Vec<_>>(), [1, 1, 2, 0]);
        at(&mut g, 0, 30);
        g.advance(0, 1, None);
        assert_eq!((g.players[0].score, g.race().awarded[0]), (1, 1));
        for i in [2, 3] {
            at(&mut g, i, 30);
            g.advance(i, 1, None);
        }
        assert_eq!((g.players[0].score, g.race().awarded[0]), (6, 6));
    }

    #[test]
    fn doorstop_blocks_low_rolls_only() {
        for (die, want) in [(4, 1), (6, 7)] {
            let mut g = race_of(&[Kind::ThrowPillow, Kind::Doorstop, Kind::Moth, Kind::LostSock]);
            at(&mut g, 1, 1);
            g.commit(0, die, 0);
            assert_eq!(pos(&g, 0), want);
        }
    }

    #[test]
    fn spaces_push_and_pillow_resists() {
        let others = [Kind::Moth, Kind::LostSock, Kind::RoboVac];
        // Space 13 in the living room is a spill of 3; 6 is a fan of 3.
        let run = |k: Kind, from: i32| {
            let mut g = race_of(&[k, others[0], others[1], others[2]]);
            at(&mut g, 0, from);
            g.advance(0, 1, None);
            pos(&g, 0)
        };
        assert_eq!(run(Kind::HallClock, 12), 10);
        assert_eq!(run(Kind::ThrowPillow, 12), 13);
        assert_eq!(run(Kind::PaperPlane, 12), 18);
        assert_eq!(run(Kind::HallClock, 5), 9);
        assert_eq!(run(Kind::PaperPlane, 5), 11);
    }

    #[test]
    fn events_say_who_moved_where_and_why() {
        let mut g = race_of(&[Kind::ThrowPillow, Kind::Moth, Kind::LostSock, Kind::RoboVac]);
        g.commit(0, 4, 0);
        let evs = &g.events[g.events.len() - 2..];
        assert_eq!(evs[0].text, "Rolled 4 + 1 from its power = 5.");
        assert_eq!(evs[1].moves, [(0, 0, 5)]);
        assert_eq!((evs[0].turn, evs[0].mover), (evs[1].turn, 0));
        assert!(g.race().turns > evs[1].turn);
    }

    #[test]
    fn nappers_stay_asleep_until_their_missed_turn_is_over() {
        let mut g = race_of(&[Kind::Moth, Kind::HallClock, Kind::LostSock, Kind::RoboVac]);
        g.race_mut().racers[1].napping = true;
        g.begin_turn(1);
        let e = g.events.iter().rev().find(|e| e.text.contains("naps through")).unwrap();
        assert!(e.racers[1].asleep());
        assert!(!g.race().racers[1].napping);
        assert_eq!(g.race().current, 2);
    }

    #[test]
    fn stretch_then_snap_back() {
        let mut g = race_of(&[Kind::RubberBand, Kind::Moth, Kind::LostSock, Kind::RoboVac]);
        g.race_mut().die = Some(1);
        g.act(Opt::Stretch).unwrap();
        assert_eq!(pos(&g, 0), 4);
        g.race_mut().current = 0;
        g.race_mut().die = Some(4);
        assert!(!g.options().contains(&Opt::Stretch));
        g.act(Opt::Keep).unwrap();
        assert_eq!(pos(&g, 0), 7);
        assert_eq!(g.race().racers[0].carry, 0);
    }

    #[test]
    fn soaked_rolls_pay_out_once() {
        let mut g = race_of(&[Kind::Houseplant, Kind::Moth, Kind::LostSock, Kind::RoboVac]);
        g.race_mut().die = Some(4);
        g.act(Opt::Soak).unwrap();
        assert_eq!(pos(&g, 0), 0);
        g.race_mut().current = 0;
        g.race_mut().die = Some(1);
        g.act(Opt::Keep).unwrap();
        assert_eq!(pos(&g, 0), 7);
        assert_eq!(g.race().racers[0].carry, 0);
    }

    #[test]
    fn snow_globe_and_teapot_listen() {
        let mut g = race_of(&[Kind::ThrowPillow, Kind::SnowGlobe, Kind::Teapot, Kind::LostSock]);
        at(&mut g, 1, 11);
        at(&mut g, 2, 5);
        at(&mut g, 3, 20);
        g.commit(0, 3, 0);
        // Leader (sock) 20 -> 18; globe 11 -> 12.
        assert_eq!([0, 1, 2, 3].map(|i| pos(&g, i)), [4, 12, 5, 18]);
        g.commit(0, 1, 0);
        assert_eq!(pos(&g, 2), 7);
    }

    #[test]
    fn smoke_detector_beeps_once_each() {
        let mut g = race_of(&[Kind::HallClock, Kind::SmokeDetector, Kind::Moth, Kind::LostSock]);
        at(&mut g, 0, 23);
        g.advance(0, 3, None);
        assert_eq!(pos(&g, 1), 2);
        g.advance(0, 1, None);
        assert_eq!(pos(&g, 1), 2);
    }

    #[test]
    fn sticky_note_sends_them_back() {
        for (kind, want) in [(Kind::HallClock, 3), (Kind::ThrowPillow, 5)] {
            let mut g = race_of(&[kind, Kind::StickyNote, Kind::Moth, Kind::LostSock]);
            at(&mut g, 1, 5);
            g.advance(0, 5, None);
            assert_eq!([pos(&g, 0), pos(&g, 1)], [want, 6]);
        }
    }

    #[test]
    fn three_home_ends_the_race_and_pays_out() {
        let mut g = race_of(&[Kind::HallClock, Kind::Teapot, Kind::Moth, Kind::LostSock, Kind::RoboVac]);
        for i in 0..3 {
            assert_eq!(g.phase, Phase::Race);
            at(&mut g, i, 27);
            g.advance(i, 5, None);
        }
        assert_eq!(g.phase, Phase::Results);
        let scores: Vec<u32> = g.players.iter().map(|p| p.score).collect();
        assert_eq!(scores, [5, 3, 1, 0, 0]);
    }

    /// Not a pass/fail test: prints how often each racer wins, for tuning.
    /// cargo test --release balance -- --ignored --nocapture
    #[test]
    #[ignore]
    fn balance() {
        let mut tally: HashMap<Kind, (f64, f64)> = HashMap::new();
        for n in 0..30_000 {
            let mut deck = Kind::ALL.to_vec();
            deck.shuffle(&mut rand::rng());
            let mut g = race_of(&deck[..4 + n % 3]);
            g.race_no = n % 4;
            // Fair start: race_of undoes the shuffled turn order, so rotate.
            let k = g.race().racers.len();
            g.begin_turn(rand::rng().random_range(0..k));
            while g.phase == Phase::Race {
                g.act(g.auto_opt()).unwrap();
            }
            for r in &g.race().racers {
                let e = tally.entry(r.kind).or_default();
                e.0 += (r.place == Some(1)) as u32 as f64 * k as f64;
                e.1 += 1.0;
            }
        }
        let mut v: Vec<_> = tally.into_iter().map(|(k, (w, n))| (w / n, k)).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (x, k) in v {
            println!("{x:.2}x  {}", k.name());
        }
    }
}
