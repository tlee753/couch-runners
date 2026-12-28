// Release builds on Windows run without a console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod board;
mod game;
mod playback;
mod racers;
mod save;
mod style;
mod tracks;
mod views;

use game::{Game, MAX_OPPONENTS, Opt, Phase};
use iced::keyboard::{self, Key, key::Named};
use iced::time::{Duration, Instant};
use iced::{Size, Subscription, Theme, window};
use playback::Playback;
use racers::Kind;
use save::Prefs;
use std::path::PathBuf;

const MAX_NAME: usize = 16;
const SIZE: Size = Size::new(1280.0, 880.0);
const MIN_SIZE: Size = Size::new(1160.0, 760.0);
/// How long each event stays up.
const SPEEDS: [(&str, u64); 3] = [("Relaxed", 1400), ("Normal", 850), ("Fast", 350)];

pub fn main() -> iced::Result {
    iced::application(|| App::load(save::path()), App::update, App::view)
        .title("Couch Runners")
        .settings(settings())
        .subscription(App::subscription)
        .theme(App::theme)
        .window(window::Settings {
            size: SIZE,
            min_size: Some(MIN_SIZE),
            ..Default::default()
        })
        .run()
}

fn settings() -> iced::Settings {
    iced::Settings {
        fonts: style::FONTS.map(Into::into).to_vec(),
        default_font: style::FONT,
        antialiasing: true,
        ..Default::default()
    }
}

pub struct App {
    prefs: Prefs,
    game: Option<Game>,
    play: Option<Playback>,
    /// As of the last frame or click.
    now: Instant,
    /// Asking whether to abandon the game.
    leaving: bool,
    notice: Option<String>,
    path: PathBuf,
}

#[derive(Debug, Clone)]
pub enum Message {
    Name(String),
    Color(usize),
    Opponents(usize),
    Start,
    Draft(Kind),
    Pick(Kind),
    Choose(Opt),
    Next,
    /// Jump ahead to your next decision, or the end of the race.
    Skip,
    Speed,
    ToggleTheme,
    Leave,
    Stay,
    /// Back to the start screen, dropping the game.
    Quit,
    Frame(Instant),
    Key(keyboard::Event),
}

/// What's on screen, which can lag behind the game while events play.
#[derive(Debug, PartialEq, Clone, Copy)]
enum Screen {
    Setup,
    Draft,
    Lineup,
    Race,
    Results,
    GameOver,
}

impl App {
    fn load(path: PathBuf) -> Self {
        let (mut prefs, game) = save::load(&path);
        prefs.speed = prefs.speed.min(SPEEDS.len() - 1);
        prefs.color = prefs.color.min(game::COLORS - 1);
        prefs.opponents = prefs.opponents.clamp(1, MAX_OPPONENTS);
        let now = Instant::now();
        let play = game.as_ref().map(|g| Playback::caught_up(g, now));
        App { prefs, game, play, now, leaving: false, notice: None, path }
    }

    fn theme(&self) -> Theme {
        style::Pal::new(self.prefs.dark).theme()
    }

    fn screen(&self) -> Screen {
        let (Some(g), Some(play)) = (&self.game, &self.play) else { return Screen::Setup };
        match g.phase {
            Phase::Draft { .. } => Screen::Draft,
            Phase::Lineup => Screen::Lineup,
            Phase::Results if play.all_shown(g) && play.resting(self.now) => Screen::Results,
            Phase::Race | Phase::Results => Screen::Race,
            Phase::GameOver => Screen::GameOver,
        }
    }

    /// The race is waiting on you, and the screen has caught up.
    fn my_move(&self) -> bool {
        let (Some(g), Some(play)) = (&self.game, &self.play) else { return false };
        g.phase == Phase::Race && !g.bot_is_up() && play.all_shown(g)
    }

    /// Something's moving, or about to.
    fn busy(&self) -> bool {
        let (Some(g), Some(play)) = (&self.game, &self.play) else { return false };
        g.bot_is_up() || !play.all_shown(g) || !play.resting(self.now)
    }

    fn subscription(&self) -> Subscription<Message> {
        let keys = keyboard::listen().map(Message::Key);
        if self.busy() { Subscription::batch([keys, window::frames().map(Message::Frame)]) } else { keys }
    }

    fn update(&mut self, message: Message) {
        self.update_at(message, Instant::now());
    }

    fn update_at(&mut self, message: Message, now: Instant) {
        self.now = now;
        let message = match message {
            Message::Key(event) => match self.shortcut(event) {
                Some(m) => m,
                None => return,
            },
            m => m,
        };
        if !matches!(message, Message::Frame(_)) {
            self.notice = None;
        }
        match message {
            Message::Name(n) => self.prefs.name = n.chars().take(MAX_NAME).collect(),
            Message::Color(c) => self.prefs.color = c,
            Message::Opponents(n) => self.prefs.opponents = n,
            Message::Start => {
                let name = self.prefs.name.trim();
                let g = Game::new(if name.is_empty() { "You" } else { name }, self.prefs.color, self.prefs.opponents);
                let mut play = Playback::caught_up(&g, now);
                play.wait(now, Duration::from_millis(600));
                (self.game, self.play) = (Some(g), Some(play));
            }
            Message::Draft(k) => self.play_my(|g| g.draft(k)),
            Message::Pick(k) => self.play_my(|g| g.pick(k)),
            Message::Choose(opt) => {
                if self.my_move() {
                    self.play_my(|g| g.choose(opt));
                }
            }
            Message::Next => {
                if self.screen() == Screen::Results {
                    self.play_my(Game::next);
                }
            }
            Message::Skip => self.skip(),
            Message::Speed => self.prefs.speed = (self.prefs.speed + 1) % SPEEDS.len(),
            Message::ToggleTheme => self.prefs.dark = !self.prefs.dark,
            Message::Leave => self.leaving = true,
            Message::Stay => self.leaving = false,
            Message::Quit => {
                self.leaving = false;
                (self.game, self.play) = (None, None);
            }
            Message::Frame(_) => {
                if !self.step() {
                    return; // nothing new to save
                }
            }
            Message::Key(_) => unreachable!("turned into another message above"),
        }
        self.save();
    }

    /// Something you did. Whatever comes of it starts showing right away.
    fn play_my(&mut self, action: impl FnOnce(&mut Game) -> Result<(), String>) {
        let (Some(g), Some(play)) = (&mut self.game, &mut self.play) else { return };
        match action(g) {
            Err(e) => self.notice = Some(e),
            Ok(()) => {
                let pace = Duration::from_millis(SPEEDS[self.prefs.speed].1);
                if !play.show_next(g, self.now, pace) {
                    play.wait(self.now, pace.mul_f32(0.6));
                }
            }
        }
    }

    /// Show the next event or make the next bot move, once it's time.
    /// Returns whether the game changed.
    fn step(&mut self) -> bool {
        let (Some(g), Some(play)) = (&mut self.game, &mut self.play) else { return false };
        // Abandoning? Hold everything until that's settled.
        if self.leaving || !play.resting(self.now) {
            return false;
        }
        let pace = Duration::from_millis(SPEEDS[self.prefs.speed].1);
        if play.show_next(g, self.now, pace) || !g.bot_is_up() {
            return false;
        }
        g.bot_move();
        if !play.show_next(g, self.now, pace) {
            play.wait(self.now, pace.mul_f32(0.6));
        }
        true
    }

    fn skip(&mut self) {
        let Some(g) = &mut self.game else { return };
        while g.bot_is_up() {
            g.bot_move();
        }
        self.play = Some(Playback::caught_up(g, self.now));
    }

    /// What a key press means right now.
    fn shortcut(&self, event: keyboard::Event) -> Option<Message> {
        let keyboard::Event::KeyPressed { key, repeat: false, modifiers, .. } = event else { return None };
        if modifiers.command() || modifiers.control() || modifiers.alt() {
            return None;
        }
        let screen = self.screen();
        if self.leaving || screen == Screen::Setup {
            return (self.leaving && key == Key::Named(Named::Escape)).then_some(Message::Stay);
        }
        let nth = match key.as_ref() {
            Key::Named(Named::Space | Named::Enter) => 0,
            Key::Character("s" | "S") => return self.busy().then_some(Message::Skip),
            Key::Character(c) => c.parse::<usize>().ok()?.checked_sub(1)?,
            _ => return None,
        };
        match screen {
            Screen::Race if self.my_move() => {
                self.game.as_ref()?.options().get(nth).copied().map(Message::Choose)
            }
            Screen::Results if nth == 0 => Some(Message::Next),
            _ => None,
        }
    }

    fn save(&mut self) {
        if let Err(e) = save::store(&self.path, &self.prefs, self.game.as_ref()) {
            self.notice = Some(format!("Couldn't save the game: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::Simulator;
    use iced_test::simulator::tap_key;

    fn app(file: &str) -> App {
        let path = std::env::temp_dir().join(format!("couch-runners-iced-test-{}-{file}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        App::load(path)
    }

    fn ui(app: &App, size: Size) -> Simulator<'_, Message> {
        Simulator::with_size(settings(), size, app.view())
    }

    /// Click something by its label, for real, and let the app handle it.
    fn click(app: &mut App, label: &str, now: Instant) {
        let mut ui = ui(app, SIZE);
        ui.click(label).unwrap_or_else(|e| panic!("can't click {label}: {e:?}"));
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(!messages.is_empty(), "{label} did nothing");
        messages.into_iter().for_each(|m| app.update_at(m, now));
    }

    fn press(app: &mut App, key: Key, now: Instant) {
        for e in tap_key(key, None) {
            if let iced::Event::Keyboard(e) = e {
                app.update_at(Message::Key(e), now);
            }
        }
    }

    /// Play through the real screens; `see` gets a look before every step.
    fn play(app: &mut App, opponents: usize, mut see: impl FnMut(&App)) {
        let mut now = Instant::now();
        app.prefs.opponents = opponents;
        click(app, "Start game", now);
        for _ in 0..200_000 {
            now += Duration::from_millis(40);
            app.now = now;
            see(app);
            match app.screen() {
                Screen::GameOver => return,
                Screen::Draft if !app.game.as_ref().unwrap().bot_is_up() => {
                    let k = app.game.as_ref().unwrap().market[0];
                    click(app, k.name(), now);
                }
                Screen::Lineup => {
                    let g = app.game.as_ref().unwrap();
                    let k = g.available(g.me())[0];
                    click(app, k.name(), now);
                }
                Screen::Race if app.my_move() => press(app, Key::Named(Named::Space), now),
                Screen::Results => press(app, Key::Named(Named::Enter), now),
                _ => {
                    assert!(app.busy(), "stuck on {:?}", app.screen());
                    app.update_at(Message::Frame(now), now);
                }
            }
        }
        panic!("the game never ended");
    }

    #[test]
    fn whole_games_play_through_the_ui() {
        for opponents in [1, 3, 5] {
            let mut app = app(&format!("play{opponents}"));
            let mut last = 0;
            play(&mut app, opponents, |app| {
                let (g, p) = (app.game.as_ref().unwrap(), app.play.as_ref().unwrap());
                // No event is ever dropped or shown twice.
                if let Some(e) = p.event(g) {
                    assert!(e.seq == last || e.seq == last + 1, "{last} then {}", e.seq);
                    last = e.seq;
                }
            });
            click(&mut app, "Play again", Instant::now());
            assert_eq!(app.screen(), Screen::Setup);
            std::fs::remove_file(&app.path).unwrap();
        }
    }

    #[test]
    fn saves_resume_mid_race() {
        let mut app = app("resume");
        let now = Instant::now();
        click(&mut app, "Start game", now);
        while app.screen() == Screen::Draft {
            app.update_at(Message::Skip, now);
            let g = app.game.as_ref().unwrap();
            if g.drafter().is_some() {
                let k = g.market[0];
                app.update_at(Message::Draft(k), now);
            }
        }
        let g = app.game.as_ref().unwrap();
        let k = g.available(g.me())[0];
        app.update_at(Message::Pick(k), now);
        app.update_at(Message::Skip, now);
        assert!(app.my_move());
        let again = App::load(app.path.clone());
        assert!(again.my_move());
        assert_eq!(serde_json::to_string(&again.game).unwrap(), serde_json::to_string(&app.game).unwrap());

        // Something unreadable is set aside, not overwritten.
        std::fs::write(&app.path, "{nope").unwrap();
        assert_eq!(App::load(app.path.clone()).screen(), Screen::Setup);
        std::fs::remove_file(app.path.with_extension("json.bad")).unwrap();
    }

    #[test]
    fn leaving_asks_first() {
        let mut app = app("leave");
        let now = Instant::now();
        click(&mut app, "Start game", now);
        click(&mut app, "New game", now);
        click(&mut app, "Keep playing", now);
        assert_eq!(app.screen(), Screen::Draft);
        click(&mut app, "New game", now);
        click(&mut app, "Abandon", now);
        assert_eq!(app.screen(), Screen::Setup);
        std::fs::remove_file(&app.path).unwrap();
    }

    /// Not a pass/fail test: renders each screen to a PNG, to look at.
    /// SNAPSHOTS=some/dir cargo test snapshots -- --ignored
    #[test]
    #[ignore]
    fn snapshots() {
        let dir = PathBuf::from(std::env::var("SNAPSHOTS").expect("set SNAPSHOTS to a folder"));
        for (opponents, dark) in [(3, true), (5, false)] {
            let mut app = app(&format!("snap{opponents}"));
            app.prefs.dark = dark;
            let shoot = |app: &App, name: &str| {
                for (size, tag) in [(SIZE, ""), (MIN_SIZE, "-min")] {
                    let file = dir.join(format!("{opponents}-{name}{tag}.png"));
                    ui(app, size).snapshot(&app.theme()).unwrap().matches_image(file).unwrap();
                }
            };
            shoot(&app, "setup");
            let mut seen: Vec<String> = vec![];
            let mut frames = 0;
            play(&mut app, opponents, |app| {
                let g = app.game.as_ref().unwrap();
                let mut name = format!("{:?}", app.screen()).to_lowercase();
                if app.screen() == Screen::Race {
                    frames += 1;
                    if app.my_move() && g.options().len() > 1 {
                        name += "-choice";
                    } else if app.play.as_ref().and_then(|p| p.event(g)).is_some_and(|e| e.racers.iter().any(|r| r.asleep())) {
                        name += "-asleep";
                    } else if frames == 700 {
                        name += "-mid";
                    } else {
                        return;
                    }
                } else if g.bot_is_up() {
                    return;
                }
                if !seen.contains(&name) {
                    shoot(app, &name);
                    seen.push(name);
                }
            });
            shoot(&app, "gameover");
            std::fs::remove_file(&app.path).unwrap();
        }
    }
}
