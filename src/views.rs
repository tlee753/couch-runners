//! What each screen looks like.

use crate::board::{Piece, board};
use crate::game::{Event, Game, MAX_OPPONENTS, Opt, Phase, Racer, TEAM, ordinal, standings};
use crate::racers::Kind;
use crate::style::{self, BLACK, BOLD, Pal};
use crate::tracks::TRACKS;
use crate::{App, Message, SPEEDS, Screen};
use iced::widget::{Column, Row, Space, button, center, column, container, row, scrollable, space, text, text_input};
use iced::{Center, Color, Element, Fill, FillPortion, Font, Length};

type El<'a> = Element<'a, Message>;

const MEDALS: [&str; 3] = ["🥇", "🥈", "🥉"];

fn words<'a>(s: impl text::IntoFragment<'a>, size: f32, font: Font, color: Color) -> text::Text<'a> {
    text(s).size(size).font(font).color(color)
}

/// One line, cut off rather than wrapped.
fn one_line<'a>(s: impl text::IntoFragment<'a>, size: f32, font: Font, color: Color) -> text::Text<'a> {
    words(s, size, font, color).wrapping(text::Wrapping::None)
}

fn big_button<'a>(label: impl text::IntoFragment<'a>, message: Message, pal: Pal) -> El<'a> {
    button(text(label).size(22).font(BOLD)).padding([14, 32]).style(style::primary(pal)).on_press(message).into()
}

fn small_button<'a>(label: impl text::IntoFragment<'a>, message: Message, pal: Pal) -> El<'a> {
    button(text(label).size(15).font(BOLD)).padding([8, 14]).style(style::secondary(pal)).on_press(message).into()
}

/// Who a racer is and what it does. `meta` goes on its own line, in its player's color.
fn racer_info<'a>(kind: Kind, meta: Option<(String, Color)>, pal: Pal) -> Row<'a, Message> {
    let mut lines = column![one_line(kind.name(), 16.0, BOLD, pal.text)].spacing(2);
    if let Some((meta, color)) = meta {
        lines = lines.push(one_line(meta, 13.0, BOLD, pal.as_text(color)));
    }
    lines = lines.push(words(kind.power(), 12.5, style::FONT, pal.text2));
    row![text(kind.emoji()).size(30), lines.width(Fill)].spacing(12).align_y(Center)
}

fn racer_button<'a>(kind: Kind, press: Option<Message>, pal: Pal) -> El<'a> {
    button(racer_info(kind, None, pal).height(Fill))
        .width(Fill)
        .height(104)
        .padding([6, 12])
        .style(style::card_button(pal))
        .on_press_maybe(press)
        .into()
}

fn die<'a>(n: i32) -> El<'a> {
    let face = if n == 0 { "×".to_string() } else { n.to_string() };
    center(words(face, 32.0, BLACK, style::INK)).width(54).height(54).style(style::boxed(style::DIE, Some(style::STRAY), 12.0)).into()
}

fn avatar<'a>(name: &str, color: Color) -> El<'a> {
    let initial: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
    center(words(initial, 13.0, BLACK, style::INK)).width(26).height(26).style(style::boxed(color, None, 13.0)).into()
}

impl App {
    pub fn view(&self) -> El<'_> {
        let pal = Pal::new(self.prefs.dark);
        let screen = self.screen();
        let body = match &self.game {
            None => self.setup(pal),
            Some(g) => match screen {
                Screen::Setup => self.setup(pal),
                Screen::Draft => draft(g, pal),
                Screen::Lineup => lineup(g, pal),
                Screen::Race => self.race(g, pal),
                Screen::Results => results(g, pal),
                Screen::GameOver => game_over(g, pal),
            },
        };
        let mut page = column![self.top(screen, pal), container(body).width(Fill).height(Fill)].spacing(12);
        if let Some(notice) = &self.notice {
            page = page.push(container(words(notice, 15.0, BOLD, pal.bad)).center_x(Fill));
        }
        if let (Some(g), Screen::Draft | Screen::Lineup | Screen::Race) = (&self.game, screen) {
            page = page.push(self.strip(g, screen, pal));
        }
        page.padding([14, 24]).into()
    }

    fn top(&self, screen: Screen, pal: Pal) -> El<'_> {
        let mut bar = row![
            row![words("COUCH", 26.0, BLACK, pal.text), words("RUNNERS", 26.0, BLACK, pal.accent)].spacing(8),
        ]
        .spacing(12)
        .align_y(Center);
        if let (Some(g), Screen::Lineup | Screen::Race | Screen::Results) = (&self.game, screen) {
            let place = format!("Race {} of {} · {}", g.race_no + 1, TRACKS.len(), g.track().name);
            bar = bar.push(words(place, 18.0, BOLD, pal.text2));
        }
        bar = bar.push(space::horizontal());
        if self.leaving {
            bar = bar
                .push(words("Abandon this game?", 15.0, BOLD, pal.text))
                .push(small_button("Abandon", Message::Quit, pal))
                .push(small_button("Keep playing", Message::Stay, pal));
        } else {
            if !matches!(screen, Screen::Setup | Screen::GameOver) {
                bar = bar
                    .push(small_button(format!("Speed: {}", SPEEDS[self.prefs.speed].0), Message::Speed, pal))
                    .push(small_button("New game", Message::Leave, pal));
            }
            bar = bar.push(small_button(if self.prefs.dark { "🌞" } else { "🌙" }, Message::ToggleTheme, pal));
        }
        bar.height(40).into()
    }

    fn setup(&self, pal: Pal) -> El<'_> {
        let field = |label: &'static str| words(label, 15.0, BOLD, pal.text2);
        let colors = (0..crate::game::COLORS).map(|c| {
            button(Space::new())
                .width(40)
                .height(40)
                .style(style::swatch(style::player(c), c == self.prefs.color, pal))
                .on_press(Message::Color(c))
                .into()
        });
        let opponents = (1..=MAX_OPPONENTS).map(|n| {
            let label = text(n).size(18).font(BOLD).center().width(Fill);
            let b = button(label).width(48).padding([9, 0]).on_press(Message::Opponents(n));
            if n == self.prefs.opponents { b.style(style::primary(pal)) } else { b.style(style::secondary(pal)) }.into()
        });
        let steps = [
            format!("🧦 Draft {TEAM} household oddballs, each with a power"),
            format!("🏁 Race them through {} rooms, one racer per race", TRACKS.len()),
            "⭐ Stop on a star to score a point".to_string(),
            "🏆 The highest score after the last race wins".to_string(),
        ];
        let steps = steps.into_iter().map(|s| words(s, 18.0, style::FONT, pal.text).into());
        let form = column![
            Column::with_children(steps).spacing(10),
            column![
                field("Your name"),
                text_input("You", &self.prefs.name).size(18).padding(12).on_input(Message::Name).on_submit(Message::Start),
            ]
            .spacing(8),
            column![field("Your color"), Row::with_children(colors).spacing(10)].spacing(8),
            column![field("Opponents"), Row::with_children(opponents).spacing(10)].spacing(8),
            container(big_button("Start game", Message::Start, pal)).center_x(Fill),
        ]
        .spacing(26);
        center(container(form).width(580).padding(32).style(style::boxed(pal.card, None, 24.0))).into()
    }

    /// Everyone's score (or draft so far) along the bottom.
    fn strip<'a>(&'a self, g: &'a Game, screen: Screen, pal: Pal) -> El<'a> {
        let shown = self.shown_event(g);
        let up = match screen {
            Screen::Draft => g.drafter(),
            Screen::Race if self.my_move() => Some(g.me()),
            Screen::Race => shown.and_then(|e| e.racers[e.mover].owner),
            _ => None,
        };
        let chips = g.players.iter().enumerate().map(|(i, p)| {
            let detail = if screen == Screen::Draft {
                p.team.iter().map(|k| k.emoji()).collect()
            } else {
                let score = shown.and_then(|e| e.scores.get(i)).copied().unwrap_or(p.score);
                format!("{score} pts")
            };
            let chip = row![
                avatar(&p.name, style::player(p.color)),
                words(&p.name, 16.0, BOLD, pal.text),
                words(detail, 16.0, style::FONT, pal.muted),
            ];
            let edge = (up == Some(i)).then_some(pal.accent);
            container(chip.spacing(8).align_y(Center)).padding([5, 12]).style(style::boxed(pal.card, edge, 18.0)).into()
        });
        container(Row::with_children(chips).spacing(10)).center_x(Fill).into()
    }

    /// The event on screen, unless we're all caught up and waiting for you.
    fn shown_event<'a>(&self, g: &'a Game) -> Option<&'a Event> {
        if self.my_move() || g.race.is_none() { None } else { self.play.as_ref()?.event(g) }
    }

    fn race<'a>(&'a self, g: &'a Game, pal: Pal) -> El<'a> {
        let (Some(race), Some(play)) = (&g.race, &self.play) else { return Space::new().into() };
        let (last, live) = (play.event(g), self.shown_event(g));
        let racers = live.map_or(&race.racers, |e| &e.racers);
        let owner = |r: &Racer| match r.owner {
            Some(p) => (g.players[p].name.as_str(), style::player(g.players[p].color)),
            None => ("Stray", style::STRAY),
        };
        let lit = live.map_or(race.current, |e| e.racer.unwrap_or(e.mover));

        let pieces = play.tokens(self.now).into_iter().zip(racers).enumerate().map(|(i, (token, r))| Piece {
            token,
            emoji: r.kind.emoji(),
            color: owner(r).1,
            lit: i == lit,
            asleep: r.asleep(),
        });
        let trail = last.and_then(|e| e.moves.first()).map(|&(i, from, to)| (owner(&racers[i]).1, from, to));

        let cards: Vec<El> = racers
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let (name, color) = owner(r);
                let mut meta = vec![name.to_string()];
                meta.extend(r.place.map(|p| format!("{}!", ordinal(p))));
                meta.extend(r.asleep().then(|| "💤 Asleep".to_string()));
                meta.extend((r.fluff > 0).then(|| format!("fluff +{}", r.fluff)));
                meta.extend((r.carry != 0).then(|| format!("next roll {}", signed(r.carry))));
                let stripe = container(Space::new()).width(6).height(Fill).style(style::boxed(color, None, 3.0));
                let info = racer_info(r.kind, Some((meta.join(" · "), color)), pal).height(Fill);
                let (bg, edge) = if i == lit { (pal.card2, Some(pal.accent)) } else { (pal.card, None) };
                container(row![stripe, info].spacing(10)).padding(8).height(112).width(Fill).style(style::boxed(bg, edge, 14.0)).into()
            })
            .collect();

        column![
            board(pal, g.track(), trail, pieces.collect()),
            in_rows(cards, if racers.len() > 4 { 3 } else { 4 }, 10.0),
            self.call(g, last, pal),
        ]
        .spacing(12)
        .into()
    }

    /// The panel under the race: whose turn it is, what just happened, and your choices.
    fn call<'a>(&'a self, g: &'a Game, last: Option<&'a Event>, pal: Pal) -> El<'a> {
        let (Some(race), Some(last)) = (&g.race, last) else { return Space::new().into() };
        let mine = self.my_move();

        let turn: Vec<&Event> = g.events.iter().filter(|e| e.turn == last.turn && e.seq <= last.seq).collect();
        let mover = &last.racers[last.mover];
        let mut dice: Vec<i32> = turn.iter().filter_map(|e| e.die).collect();
        // Popcorn's dice add up; anyone else's reroll replaces the last one.
        if mover.kind != Kind::Popcorn {
            dice.drain(..dice.len().saturating_sub(1));
        }
        dice.drain(..dice.len().saturating_sub(4));
        let recent = &turn[turn.len().saturating_sub(3)..];
        let log = recent.iter().enumerate().map(|(k, e)| {
            let (size, color) = if k + 1 == recent.len() { (17.0, pal.text) } else { (14.0, pal.text2) };
            let moves = e.moves.iter().map(|&(i, from, to)| {
                let label = format!("{} {} → {}", e.racers[i].kind.emoji(), space_name(from), space_name(to));
                let color = if to < from { pal.bad } else { pal.good };
                container(one_line(label, 13.0, BOLD, color)).padding([1, 8]).style(style::boxed(pal.card2, None, 8.0)).into()
            });
            row![words(&e.text, size, BOLD, color), Row::with_children(moves).spacing(6)].spacing(10).align_y(Center).into()
        });

        let recap = row![
            Row::with_children(dice.into_iter().map(die)).spacing(8),
            Column::with_children(log).spacing(5).width(Fill),
        ]
        .spacing(18)
        .align_y(Center)
        .width(FillPortion(3));

        let side: El = if mine {
            let title = if race.die.is_some() { "Keep it?" } else { "Your turn!" };
            let options = g.options();
            let hint = if options.len() > 1 { "Space for the first, or press its number" } else { "or press Space" };
            let buttons = options.into_iter().enumerate().map(|(k, o)| option_button(g, o, k == 0, pal));
            column![
                row![words(title, 20.0, BLACK, pal.accent), words(hint, 12.0, style::FONT, pal.muted)].spacing(10).align_y(Center),
                Row::with_children(buttons).spacing(10),
            ]
            .spacing(8)
            .into()
        } else {
            let who = match mover.owner {
                _ if last.turn == 0 => "Get ready…".to_string(),
                None => format!("{} (stray)", mover.kind.name()),
                Some(p) if p == g.me() => format!("Your {}", mover.kind.name()),
                Some(p) => format!("{}'s {}", g.players[p].name, mover.kind.name()),
            };
            let home = g.phase == Phase::Results || race.racers.iter().any(|r| r.owner == Some(g.me()) && r.place.is_some());
            let label = if home { "Skip to the results (S)" } else { "Skip to my turn (S)" };
            column![words(who, 18.0, BOLD, pal.text), small_button(label, Message::Skip, pal)].spacing(10).into()
        };
        // A fixed height, so a busy turn never resizes the track.
        container(row![recap, container(side).width(FillPortion(2))].spacing(20).align_y(Center).height(Fill))
            .padding([8, 20])
            .height(124)
            .width(Fill)
            .style(style::boxed(pal.card, mine.then_some(pal.accent), 18.0))
            .into()
    }
}

/// Lay cards out in rows of `across`, keeping their widths even in a short last row.
fn in_rows(cards: Vec<El<'_>>, across: usize, gap: f32) -> El<'_> {
    let mut rows = Column::new().spacing(gap);
    let mut cards = cards.into_iter().peekable();
    while cards.peek().is_some() {
        let mut r = Row::new().spacing(gap);
        for _ in 0..across {
            r = r.push(cards.next().unwrap_or_else(|| Space::new().width(Fill).into()));
        }
        rows = rows.push(r);
    }
    rows.into()
}

fn space_name(pos: i32) -> String {
    match pos {
        0 => "GO".into(),
        crate::tracks::FINISH => "🏁".into(),
        n => n.to_string(),
    }
}

fn signed(n: i32) -> String {
    format!("{}{}", if n < 0 { "−" } else { "+" }, n.abs())
}

/// What each choice says on its button.
fn option_button<'a>(g: &Game, opt: Opt, first: bool, pal: Pal) -> El<'a> {
    let die = g.race.as_ref().and_then(|r| r.die).unwrap_or(0);
    let (label, sub) = match opt {
        Opt::Roll => (g.my_fixed_move().map_or("🎲 Roll".into(), |n| format!("Go! Move {n}")), String::new()),
        Opt::Jump => ("🧦 Vanish".into(), "to the next racer ahead".into()),
        Opt::Odd => ("Call odd".into(), "and roll".into()),
        Opt::Even => ("Call even".into(), "and roll".into()),
        Opt::Keep if die == 0 => ("Stay put".into(), String::new()),
        Opt::Keep => (format!("Keep the {die}"), String::new()),
        Opt::Reroll => ("🗃️ Reroll".into(), "up to twice a turn".into()),
        Opt::Soak => ("🪴 Soak it up".into(), format!("stay here, +{} next turn", die + 2)),
        Opt::Stretch => ("🪢 Stretch for +3".into(), "−1 on your next roll".into()),
        Opt::GetUp => ("🥔 Get up for +4".into(), "twice per race".into()),
    };
    let mut lines = column![text(label).size(17).font(BOLD)].align_x(Center).width(Fill);
    if !sub.is_empty() {
        lines = lines.push(text(sub).size(12));
    }
    let b = button(container(lines).center_y(Fill)).width(Fill).height(58).padding([4, 10]).on_press(Message::Choose(opt));
    if first || opt == Opt::Even { b.style(style::primary(pal)) } else { b.style(style::secondary(pal)) }.into()
}

fn heading<'a>(s: impl text::IntoFragment<'a>, pal: Pal) -> El<'a> {
    container(words(s, 28.0, BLACK, pal.text)).center_x(Fill).into()
}

fn draft(g: &Game, pal: Pal) -> El<'_> {
    let up = g.drafter().unwrap_or(0);
    let mine = up == g.me();
    let title = if mine {
        format!("Your pick! ({} of {TEAM})", g.players[up].team.len() + 1)
    } else {
        format!("{} is picking…", g.players[up].name)
    };
    let cards = g.market.iter().map(|&k| racer_button(k, mine.then_some(Message::Draft(k)), pal)).collect();
    column![heading(title, pal), scrollable(in_rows(cards, 4, 10.0)).height(Fill)].spacing(12).into()
}

fn lineup(g: &Game, pal: Pal) -> El<'_> {
    let track = g.track();
    let left = g.available(g.me());
    let pays: Vec<String> = MEDALS.iter().zip(track.points).map(|(m, n)| format!("{m} {n}")).collect();
    let ask = if left.len() == 1 { "Your last racer is up. Click to start!" } else { "Who's running? The others pick in secret too." };
    let cards = left.into_iter().map(|k| racer_button(k, Some(Message::Pick(k)), pal)).collect();
    column![
        heading(format!("Next up: the {}", track.name), pal),
        container(words(track.blurb, 17.0, style::FONT, pal.text2)).center_x(Fill),
        board(pal, track, None, vec![]),
        container(words(pays.join("     "), 20.0, BOLD, pal.text)).center_x(Fill),
        container(words(ask, 17.0, BOLD, pal.accent)).center_x(Fill),
        in_rows(cards, 4, 10.0),
    ]
    .spacing(12)
    .into()
}

fn scoreboard(g: &Game, pal: Pal) -> El<'_> {
    let rows = standings(&g.players).into_iter().map(|(rank, i)| {
        let p = &g.players[i];
        let ran = g.race.as_ref().and_then(|r| r.racers.iter().find(|r| r.owner == Some(i)));
        let gain = g.race.as_ref().map_or(0, |r| r.awarded[i]);
        let line = row![
            words(rank.to_string(), 20.0, BOLD, pal.muted).width(24),
            avatar(&p.name, style::player(p.color)),
            text(ran.map_or("", |r| r.kind.emoji())).size(20).width(Length::Fixed(if ran.is_some() { 28.0 } else { 0.0 })),
            words(&p.name, 20.0, BOLD, pal.text),
            space::horizontal(),
            words(if gain > 0 { format!("+{gain}") } else { String::new() }, 20.0, BOLD, pal.good),
            words(p.score.to_string(), 20.0, BLACK, pal.text).width(44).align_x(iced::Right),
        ];
        let edge = p.human.then_some(pal.accent);
        container(line.spacing(14).align_y(Center)).padding([9, 16]).style(style::boxed(pal.card, edge, 14.0)).into()
    });
    Column::with_children(rows).spacing(8).width(700).into()
}

fn results(g: &Game, pal: Pal) -> El<'_> {
    let Some(race) = &g.race else { return Space::new().into() };
    let mut home: Vec<&Racer> = race.racers.iter().filter(|r| r.place.is_some()).collect();
    home.sort_by_key(|r| r.place);
    let podium: Vec<String> =
        MEDALS.iter().zip(&home).map(|(m, r)| format!("{m} {} {}", r.kind.emoji(), r.kind.name())).collect();
    let mine = race.racers.iter().find(|r| r.owner == Some(g.me()));
    let how = mine.map_or(String::new(), |r| match r.place {
        Some(p) => format!("Your {} came {}!", r.kind.name(), ordinal(p)),
        None => format!("Your {} didn't make it home.", r.kind.name()),
    });
    let next = if g.race_no + 1 < TRACKS.len() { "Next race" } else { "Final scores" };
    center(
        column![
            words(podium.join("     "), 26.0, BLACK, pal.text),
            words(how, 18.0, BOLD, pal.text2),
            scoreboard(g, pal),
            big_button(next, Message::Next, pal),
        ]
        .spacing(22)
        .align_x(Center),
    )
    .into()
}

fn game_over(g: &Game, pal: Pal) -> El<'_> {
    let top: Vec<usize> = standings(&g.players).into_iter().filter(|(rank, _)| *rank == 1).map(|(_, i)| i).collect();
    let title = match top[..] {
        [i] if i == g.me() => "🏆 You win!".to_string(),
        [i] => format!("🏆 {} wins!", g.players[i].name),
        _ => {
            let names: Vec<&str> = top.iter().map(|&i| g.players[i].name.as_str()).collect();
            format!("🏆 A tie: {}!", names.join(" & "))
        }
    };
    center(
        column![words(title, 36.0, BLACK, pal.text), scoreboard(g, pal), big_button("Play again", Message::Quit, pal)]
            .spacing(24)
            .align_x(Center),
    )
    .into()
}
