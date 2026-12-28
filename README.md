# Couch Runners, for one

A single-player desktop version of [couch-runners](https://github.com/tlee753/couch-runners/tree/main), in Rust
and [iced](https://iced.rs) 0.14. Draft a team of household oddballs, each with
a power that bends the rules, and race them through the house against 1 to 5
bots. No server, no phones, no network.

![A race](docs/race.png)

## Run

```sh
cargo run --release
```

## How a game goes

1. **Draft** 4 racers. The order reverses each round.
2. **Line up.** Before each race, pick who runs. Each racer runs once, and the
   bots pick in secret. The lowest score goes first.
3. **Race.** Roll and move. Some powers give you a choice.
4. A race ends when three racers are home, or only one is still running. After
   4 races, the highest score wins. Race wins break ties.

Spaces only count when your own move ends on them: ⭐ score a point, 💨 blown
forward, 💦 slide back, 💤 miss your next turn. With 1 or 2 opponents, strays
fill the track up to 4 racers. They can take places (and points) from you.

| Key | |
|---|---|
| Space / Enter | first choice, or on to the next race |
| 1, 2 | pick a choice by number |
| S | skip ahead to your next decision |

The game saves after every move and picks up where you left off, in your
system's app data folder (`~/Library/Application Support/couch-runners-iced` on a
Mac). Use another file with `SAVE_FILE=other.json`.

## Code

- `src/game.rs`: all the rules, and the bots. Everything that happens in a race
  is an `Event` with a snapshot of the race at that moment.
- `src/racers.rs`, `src/tracks.rs`: the 24 racers and the four rooms.
- `src/playback.rs`: shows events one at a time and glides the tokens.
- `src/board.rs`: draws the track. `src/views.rs`: every screen.
- `src/save.rs`: settings and saved game. `src/style.rs`: colors and fonts.

## Test

```sh
cargo test                                          # rules, and whole games through the UI
cargo test balance -- --ignored --nocapture         # win rate per racer
SNAPSHOTS=/some/dir cargo test snapshots -- --ignored  # render every screen
```

If powers change, rerun `balance` and update `Kind::strength`, which the bots
draft by.

## License

GPL-3.0. See [LICENSE](LICENSE).
