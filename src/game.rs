//! Game state and rules. All mutations go through `Game::apply`, which
//! validates the action and returns a human-readable error if it's illegal.

use crate::racers::Kind;
use crate::tracks::{Space, TRACKS, Track};
use rand::Rng;
use rand::seq::{IndexedRandom, SliceRandom};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Player colors, in the order the picker shows them.
const COLORS: [&str; 8] = [
    "#ff4d6d", // red
    "#ff8c1a", // orange
    "#ffd23f", // yellow
    "#7bd84a", // green
    "#3fa7ff", // sky
    "#a45bff", // purple
    "#ff5bd1", // pink
    "#f0f0f0", // white
];
const MIN_PLAYERS: usize = 2;
const MAX_PLAYERS: usize = 6;
const MAX_NAME: usize = 16;
/// Each player drafts one racer per race.
const TEAM: usize = TRACKS.len();
/// Strays join until this many racers are on the track.
const MIN_FIELD: usize = 4;
/// Junk Drawer's rerolls per turn.
const REROLLS: u8 = 2;
/// A race that somehow drags on is called off after this many turns.
const MAX_TURNS: u32 = 400;
const KEEP_EVENTS: usize = 80;
/// How long the TV shows each event. Phones and strays wait for it too.
const PACE_MS: u64 = 1400;

type R = Result<(), String>;

fn err<T>(msg: &str) -> Result<T, String> {
    Err(msg.to_string())
}

fn d6() -> i32 {
    rand::rng().random_range(1..=6)
}

#[derive(Serialize, Deserialize)]
pub struct Player {
    pub name: String,
    pub color: String,
    pub token: String,
    /// Join order. Seats are shuffled at the start, but the host stays put.
    joined: u32,
    pub score: u32,
    pub wins: u32,
    pub team: Vec<Kind>,
    pub used: Vec<Kind>,
    /// Secret pick for the coming race.
    pub pick: Option<Kind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Phase {
    Lobby,
    /// Snake draft; `step` counts picks made.
    Draft { step: usize },
    /// Everyone secretly picks who to send out.
    Lineup,
    Race,
    Results,
    GameOver,
}

/// Something the racer whose turn it is can choose to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

#[derive(Serialize, Deserialize)]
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
    fluff: i32,
    /// Added to the next roll (Houseplant, Rubber Band).
    carry: i32,
    /// Uses of a power that runs out (Lost Sock, Couch Potato).
    #[serde(alias = "jumps")]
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
    #[serde(default)]
    rerolls: u8,
    turns: u32,
    /// Points won in this race, by player: stars as they're reached, places at the end.
    pub awarded: Vec<u32>,
}

/// One thing that happened, for the TV to play back in order.
#[derive(Clone, Serialize, Deserialize)]
pub struct Event {
    pub seq: u64,
    pub text: String,
    /// The racer it's about.
    pub racer: Option<usize>,
    pub die: Option<i32>,
    /// Everyone's position after it happened.
    pub pos: Vec<i32>,
    /// Who was asleep after it happened.
    #[serde(default)]
    pub napping: Vec<bool>,
    /// Who it moved: (racer, from, to).
    #[serde(default)]
    pub moves: Vec<(usize, i32, i32)>,
    /// Which turn of the race it's part of (0 before the first), and whose.
    #[serde(default)]
    pub turn: u32,
    #[serde(default)]
    pub mover: usize,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Join {
        name: String,
        /// One of `COLORS`; omitted means "first free one".
        #[serde(default)]
        color: Option<String>,
    },
    Rename { name: String },
    /// Take over a disconnected player's seat (e.g. their phone died).
    Claim { seat: usize },
    Leave,
    Kick { seat: usize },
    Start,
    NewGame,
    Draft { racer: Kind },
    Pick { racer: Kind },
    Choose { opt: Opt },
    /// Host: on from the results screen.
    Next,
    /// Host: play for whoever everyone's waiting on.
    Nudge,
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
    events: Vec<Event>,
    seq: u64,
    /// Open websocket count per player token. Not saved: on load, everyone
    /// starts offline and their phones reconnect with their stored token.
    #[serde(skip)]
    online: HashMap<String, u32>,
    /// When the TV will be done showing everything up to `paced_seq`.
    #[serde(skip)]
    shown_at: u64,
    #[serde(skip)]
    paced_seq: u64,
}

impl Game {
    pub fn new() -> Self {
        Game {
            players: vec![],
            phase: Phase::Lobby,
            race_no: 0,
            market: vec![],
            leftovers: vec![],
            race: None,
            events: vec![],
            seq: 0,
            online: HashMap::new(),
            shown_at: 0,
            paced_seq: 0,
        }
    }

    pub fn resume_after_load(&mut self, now: u64) {
        // Give the TV a moment to reconnect before any stray moves.
        self.paced_seq = self.seq;
        self.shown_at = now + 5000;
    }

    pub fn set_online(&mut self, token: &str, delta: i32) {
        let n = self.online.entry(token.to_string()).or_insert(0);
        *n = (*n as i32 + delta).max(0) as u32;
    }

    fn connected(&self, p: usize) -> bool {
        self.online.get(&self.players[p].token).copied().unwrap_or(0) > 0
    }

    /// The earliest to join who's still connected shares host controls with the TV.
    fn host(&self) -> Option<usize> {
        (0..self.players.len()).filter(|&p| self.connected(p)).min_by_key(|&p| self.players[p].joined)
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

    // ---------------------------------------------------------------- actions

    pub fn apply(&mut self, token: Option<&str>, action: Action, _now: u64) -> R {
        let me = token.and_then(|t| self.players.iter().position(|p| p.token == t));
        let is_host = token.is_none() || (me.is_some() && me == self.host());
        let host_only = || if is_host { Ok(()) } else { err("Only the host can do that") };
        match action {
            Action::Join { name, color } => self.join(token, me, name, color),
            Action::Rename { name } => {
                let p = me.ok_or("You are not in this game")?;
                self.players[p].name = clean_name(&name)?;
                Ok(())
            }
            Action::Claim { seat } => {
                let Some(token) = token else { return err("Only player devices can take a seat") };
                if me.is_some() {
                    return err("You already have a seat");
                }
                if seat >= self.players.len() {
                    return err("No such seat");
                }
                if self.connected(seat) {
                    return err("That player is still connected");
                }
                self.players[seat].token = token.to_string();
                Ok(())
            }
            Action::Leave => {
                let p = me.ok_or("You are not in this game")?;
                if self.phase != Phase::Lobby {
                    return err("You can only leave from the lobby");
                }
                self.players.remove(p);
                Ok(())
            }
            Action::Kick { seat } => {
                host_only()?;
                if self.phase != Phase::Lobby {
                    return err("Players can only be removed in the lobby");
                }
                if seat >= self.players.len() {
                    return err("No such seat");
                }
                self.players.remove(seat);
                Ok(())
            }
            Action::Start => {
                host_only()?;
                self.start()
            }
            Action::NewGame => {
                host_only()?;
                // Players whose phones are gone don't carry over.
                let online = &self.online;
                self.players.retain(|p| online.get(&p.token).copied().unwrap_or(0) > 0);
                self.phase = Phase::Lobby;
                self.race = None;
                self.race_no = 0;
                self.events.clear();
                Ok(())
            }
            Action::Draft { racer } => {
                let p = me.ok_or("You are not in this game")?;
                if self.drafter() != Some(p) {
                    return err("It's not your pick");
                }
                self.draft(p, racer)
            }
            Action::Pick { racer } => {
                let p = me.ok_or("You are not in this game")?;
                self.pick(p, racer)
            }
            Action::Choose { opt } => {
                let p = me.ok_or("You are not in this game")?;
                if self.phase != Phase::Race {
                    return err("There's no race on");
                }
                let race = self.race();
                if race.racers[race.current].owner != Some(p) {
                    return err("It's not your turn");
                }
                self.choose(opt)
            }
            Action::Next => {
                host_only()?;
                if self.phase != Phase::Results {
                    return err("Nothing to skip right now");
                }
                self.after_results();
                Ok(())
            }
            Action::Nudge => {
                host_only()?;
                self.nudge()
            }
        }
    }

    fn join(&mut self, token: Option<&str>, me: Option<usize>, name: String, color: Option<String>) -> R {
        let Some(token) = token else { return err("Only player devices can join") };
        let name = clean_name(&name)?;
        if self.phase != Phase::Lobby {
            return err("A game is already in progress");
        }
        let taken = |c: &str| self.players.iter().enumerate().any(|(i, p)| Some(i) != me && p.color == c);
        if let Some(c) = &color {
            if !COLORS.contains(&c.as_str()) {
                return err("That's not one of the colors");
            }
            if taken(c) {
                return err("Someone else already has that color");
            }
        }
        if let Some(i) = me {
            self.players[i].name = name;
            if let Some(c) = color {
                self.players[i].color = c;
            }
            return Ok(());
        }
        if self.players.len() >= MAX_PLAYERS {
            return err("The game is full");
        }
        let color = color
            .or_else(|| COLORS.iter().find(|c| !taken(c)).map(|c| c.to_string()))
            .expect("more colors than seats");
        let joined = self.players.iter().map(|p| p.joined + 1).max().unwrap_or(0);
        self.players.push(Player {
            joined,
            name,
            color,
            token: token.to_string(),
            score: 0,
            wins: 0,
            team: vec![],
            used: vec![],
            pick: None,
        });
        Ok(())
    }

    fn start(&mut self) -> R {
        if self.phase != Phase::Lobby {
            return err("The game has already started");
        }
        let n = self.players.len();
        if n < MIN_PLAYERS {
            return err("Need at least 2 players");
        }
        let mut deck = Kind::ALL.to_vec();
        deck.shuffle(&mut rand::rng());
        // A few extra, so even the last pick is a choice (except with 6).
        self.leftovers = deck.split_off((n * TEAM + 3).min(deck.len()));
        self.market = deck;
        self.market.sort_by_key(|k| *k as usize);
        self.players.shuffle(&mut rand::rng());
        for p in &mut self.players {
            p.score = 0;
            p.wins = 0;
            p.team.clear();
            p.used.clear();
            p.pick = None;
        }
        self.race_no = 0;
        self.race = None;
        self.events.clear();
        self.phase = Phase::Draft { step: 0 };
        Ok(())
    }

    // ------------------------------------------------------- draft and lineup

    /// Whose pick it is: there and back again, so the last to pick goes twice.
    fn drafter(&self) -> Option<usize> {
        let Phase::Draft { step } = self.phase else { return None };
        let n = self.players.len();
        let (round, k) = (step / n, step % n);
        Some(if round.is_multiple_of(2) { k } else { n - 1 - k })
    }

    fn draft(&mut self, p: usize, racer: Kind) -> R {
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
            self.to_lineup();
        }
        Ok(())
    }

    fn to_lineup(&mut self) {
        self.phase = Phase::Lineup;
        self.race = None;
        for p in &mut self.players {
            p.pick = None;
        }
        // Only one racer left: nothing to decide.
        if self.race_no == TEAM - 1 {
            for p in 0..self.players.len() {
                let last = self.available(p)[0];
                self.pick(p, last).expect("the last racer can run");
            }
        }
    }

    fn available(&self, p: usize) -> Vec<Kind> {
        let pl = &self.players[p];
        pl.team.iter().copied().filter(|k| !pl.used.contains(k)).collect()
    }

    fn pick(&mut self, p: usize, racer: Kind) -> R {
        if self.phase != Phase::Lineup {
            return err("You can't pick a racer right now");
        }
        if !self.available(p).contains(&racer) {
            return err("That racer isn't available");
        }
        self.players[p].pick = Some(racer);
        if self.players.iter().all(|p| p.pick.is_some()) {
            self.start_race();
        }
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
        let pos: Vec<i32> = self.race.iter().flat_map(|r| &r.racers).map(|r| r.pos).collect();
        let napping = self.race.iter().flat_map(|r| &r.racers).map(Racer::asleep).collect();
        let moves = self.events.last().map_or(vec![], |last| {
            let steps = last.pos.iter().zip(&pos).enumerate();
            steps.filter(|(_, (a, b))| a != b).map(|(i, (&a, &b))| (i, a, b)).collect()
        });
        let (turn, mover) = self.race.as_ref().map_or((0, 0), |r| (r.turns, r.current));
        self.events.push(Event { seq: self.seq, text, racer, die, pos, napping, moves, turn, mover });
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

    fn current_is_stray(&self) -> bool {
        self.phase == Phase::Race && self.race().racers[self.race().current].owner.is_none()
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

    fn choose(&mut self, opt: Opt) -> R {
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

    fn after_results(&mut self) {
        if self.race_no + 1 < TRACKS.len() {
            self.race_no += 1;
            self.to_lineup();
        } else {
            self.race = None;
            self.phase = Phase::GameOver;
        }
    }

    // ------------------------------------------------- strays and the autopilot

    /// A sensible choice for a stray, or for someone who's wandered off.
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
        if has(Opt::Reroll) && die <= 4 - race.rerolls as i32 {
            Opt::Reroll
        } else if has(Opt::GetUp) {
            Opt::GetUp
        } else if has(Opt::Stretch) {
            Opt::Stretch
        } else if has(Opt::Soak) && race.racers[i].pos + die < self.track().finish {
            Opt::Soak
        } else {
            Opt::Keep
        }
    }

    /// Make one move for whoever the game is waiting on.
    fn nudge(&mut self) -> R {
        match self.phase {
            Phase::Draft { .. } => {
                let p = self.drafter().unwrap();
                let k = *self.market.choose(&mut rand::rng()).unwrap();
                self.draft(p, k)
            }
            Phase::Lineup => {
                let p = self.players.iter().position(|p| p.pick.is_none()).ok_or("Everyone has picked")?;
                let k = *self.available(p).choose(&mut rand::rng()).unwrap();
                self.pick(p, k)
            }
            Phase::Race => self.choose(self.auto_opt()),
            _ => err("Nobody to play for right now"),
        }
    }

    /// Strays move on their own, once the TV has had time to show the last turn.
    pub fn tick(&mut self, now: u64) -> bool {
        let new = self.seq.saturating_sub(self.paced_seq).min(12);
        if new > 0 {
            self.paced_seq = self.seq;
            self.shown_at = self.shown_at.max(now) + new * PACE_MS;
        }
        if !self.current_is_stray() || now < self.shown_at + 800 {
            return false;
        }
        self.choose(self.auto_opt()).expect("autopilot plays legal moves");
        true
    }

    // ------------------------------------------------------------------- view

    /// Everyone the game is waiting on.
    fn waiting(&self, p: usize) -> bool {
        match self.phase {
            Phase::Draft { .. } => self.drafter() == Some(p),
            Phase::Lineup => self.players[p].pick.is_none(),
            Phase::Race => self.race().racers[self.race().current].owner == Some(p),
            _ => false,
        }
    }

    pub fn view(&self, token: Option<&str>, _now: u64) -> Value {
        let me = token.and_then(|t| self.players.iter().position(|p| p.token == t));
        let players: Vec<Value> = self
            .players
            .iter()
            .enumerate()
            .map(|(i, p)| {
                json!({
                    "name": p.name, "color": p.color, "score": p.score, "wins": p.wins,
                    "team": p.team, "used": p.used,
                    // That they've picked is public; what they've picked isn't.
                    "picked": p.pick.is_some(),
                    "waiting": self.waiting(i),
                    "connected": self.connected(i),
                })
            })
            .collect();
        let race = self.race.as_ref().map(|r| {
            json!({
                "racers": r.racers.iter().map(|x| json!({
                    "kind": x.kind, "owner": x.owner, "pos": x.pos, "place": x.place, "napping": x.asleep(),
                    "fluff": x.fluff, "carry": x.carry,
                })).collect::<Vec<_>>(),
                "current": r.current,
                "die": r.die,
                "awarded": r.awarded,
            })
        });
        let t = self.track();
        let spaces: Vec<Value> = t
            .spaces
            .iter()
            .map(|(p, s)| {
                let mut v = serde_json::to_value(s).unwrap();
                v["pos"] = json!(p);
                v
            })
            .collect();
        let cast: serde_json::Map<String, Value> = Kind::ALL
            .iter()
            .map(|k| {
                let id = serde_json::to_value(k).unwrap().as_str().unwrap().to_string();
                (id, json!({ "name": k.name(), "emoji": k.emoji(), "power": k.power() }))
            })
            .collect();
        json!({
            "type": "state",
            "phase": self.phase,
            "race_no": self.race_no,
            "race_count": TRACKS.len(),
            "track": { "name": t.name, "blurb": t.blurb, "finish": t.finish, "spaces": spaces, "points": t.points },
            "cast": cast,
            "players": players,
            "colors": COLORS,
            "min_players": MIN_PLAYERS,
            "max_players": MAX_PLAYERS,
            "team_size": TEAM,
            "market": self.market,
            "race": race,
            "events": self.events,
            "pace": PACE_MS,
            "me": me.map(|p| {
                let mine = self.phase == Phase::Race && self.waiting(p);
                json!({
                    "index": p,
                    "host": self.host() == Some(p),
                    "pick": self.players[p].pick,
                    "options": if mine { self.options() } else { vec![] },
                    "fixed": if mine { self.fixed_move(self.race().current) } else { None },
                })
            }),
        })
    }
}

fn clean_name(name: &str) -> Result<String, String> {
    let name: String = name.trim().chars().take(MAX_NAME).collect();
    if name.is_empty() { err("Enter a name") } else { Ok(name) }
}

fn plural(n: i32, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

fn ordinal(n: usize) -> String {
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

    fn lobby(n: usize) -> Game {
        let mut g = Game::new();
        for i in 0..n {
            let t = format!("t{i}");
            g.set_online(&t, 1);
            g.apply(Some(&t), Action::Join { name: format!("P{i}"), color: None }, 0).unwrap();
        }
        g
    }

    /// Two players' racers plus others, on the first track, ready to go.
    fn race_of(kinds: &[Kind]) -> Game {
        let mut g = lobby(kinds.len());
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

    /// Whole games through the public API, picking random legal moves.
    #[test]
    fn random_games_finish() {
        let mut rng = rand::rng();
        for game_no in 0..400 {
            let n = 2 + game_no % 5;
            let mut g = lobby(n);
            g.apply(None, Action::Start, 0).unwrap();
            let (mut now, mut steps) = (0, 0);
            while g.phase != Phase::GameOver {
                steps += 1;
                assert!(steps < 20_000, "game {game_no} did not finish");
                now += 20_000;
                if g.phase == Phase::Results {
                    g.apply(None, Action::Next, now).unwrap();
                } else if g.current_is_stray() {
                    g.tick(now);
                } else if g.phase == Phase::Race && rng.random_bool(0.8) {
                    let owner = g.race().racers[g.race().current].owner.unwrap();
                    let tok = g.players[owner].token.clone();
                    let v = g.view(Some(&tok), now);
                    let opts = v["me"]["options"].as_array().unwrap().clone();
                    let opt = serde_json::from_value(opts.choose(&mut rng).unwrap().clone()).unwrap();
                    g.apply(Some(&tok), Action::Choose { opt }, now).unwrap();
                } else {
                    g.apply(None, Action::Nudge, now).unwrap();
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
                    let online = g.online.clone();
                    g = serde_json::from_str(&serde_json::to_string(&g).unwrap()).unwrap();
                    g.online = online;
                    g.resume_after_load(now);
                }
            }
            assert!(g.players.iter().all(|p| p.team.len() == TEAM && p.used.len() == TEAM));
        }
    }

    #[test]
    fn picks_stay_secret() {
        let mut g = lobby(3);
        g.apply(None, Action::Start, 0).unwrap();
        while g.phase != Phase::Lineup {
            g.apply(None, Action::Nudge, 0).unwrap();
        }
        let (tok, k) = (g.players[0].token.clone(), g.players[0].team[0]);
        g.apply(Some(&tok), Action::Pick { racer: k }, 0).unwrap();
        assert!(g.view(Some(&tok), 0)["me"]["pick"].is_string());
        let other = g.players[1].token.clone();
        for v in [g.view(None, 0), g.view(Some(&other), 0)] {
            assert_eq!(v["players"][0]["picked"], true);
            assert!(v["players"][0].get("pick").is_none());
            assert!(v["me"]["pick"].is_null());
        }
    }

    #[test]
    fn host_survives_the_seat_shuffle() {
        for _ in 0..20 {
            let mut g = lobby(5);
            g.apply(Some("t0"), Action::Start, 0).unwrap();
            assert_eq!(g.view(Some("t0"), 0)["me"]["host"], true);
            g.set_online("t0", -1);
            assert_eq!(g.view(Some("t1"), 0)["me"]["host"], true);
        }
    }

    #[test]
    fn only_the_right_person_acts() {
        let mut g = race_of(&[Kind::Moth, Kind::Teapot, Kind::Doorstop, Kind::SnowGlobe]);
        assert!(g.apply(Some("t1"), Action::Choose { opt: Opt::Roll }, 0).is_err());
        assert!(g.apply(Some("t1"), Action::Nudge, 0).is_err());
        assert!(g.apply(Some("t0"), Action::Choose { opt: Opt::Reroll }, 0).is_err());
        assert!(g.apply(Some("t0"), Action::Choose { opt: Opt::Roll }, 0).is_ok());
    }

    #[test]
    fn junk_drawer_rerolls_twice_a_turn() {
        let mut g = race_of(&[Kind::JunkDrawer, Kind::ThrowPillow, Kind::Moth, Kind::LostSock]);
        g.choose(Opt::Roll).unwrap();
        g.choose(Opt::Reroll).unwrap();
        assert_eq!(g.race().current, 0);
        // The second reroll stands: nothing left to decide.
        g.choose(Opt::Reroll).unwrap();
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
            g.choose(Opt::GetUp).unwrap();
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
        assert!(e.napping[1]);
        assert!(!g.race().racers[1].napping);
        assert_eq!(g.race().current, 2);
    }

    #[test]
    fn stretch_then_snap_back() {
        let mut g = race_of(&[Kind::RubberBand, Kind::Moth, Kind::LostSock, Kind::RoboVac]);
        g.race_mut().die = Some(1);
        g.choose(Opt::Stretch).unwrap();
        assert_eq!(pos(&g, 0), 4);
        g.race_mut().current = 0;
        g.race_mut().die = Some(4);
        assert!(!g.options().contains(&Opt::Stretch));
        g.choose(Opt::Keep).unwrap();
        assert_eq!(pos(&g, 0), 7);
        assert_eq!(g.race().racers[0].carry, 0);
    }

    #[test]
    fn soaked_rolls_pay_out_once() {
        let mut g = race_of(&[Kind::Houseplant, Kind::Moth, Kind::LostSock, Kind::RoboVac]);
        g.race_mut().die = Some(4);
        g.choose(Opt::Soak).unwrap();
        assert_eq!(pos(&g, 0), 0);
        g.race_mut().current = 0;
        g.race_mut().die = Some(1);
        g.choose(Opt::Keep).unwrap();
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
            // Fair start: turn order was shuffled away by race_of, so rotate.
            let k = g.race().racers.len();
            g.begin_turn(rand::rng().random_range(0..k));
            while g.phase == Phase::Race {
                g.nudge().unwrap();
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
