# Couch Runners

A racing game for the living room, for 2 to 6 players. Everyone drafts a team
of household oddballs, each with a power that bends the rules, and races them
through the house. A TV shows the track; everyone plays from their phone.

![A race on the TV](docs/screenshots/tv-race.png)

<p>
  <img src="docs/screenshots/phone-draft.png" alt="Drafting racers on a phone" width="300">
  <img src="docs/screenshots/phone-race.png" alt="Deciding what to do with a roll on a phone" width="300">
</p>

## How a game goes

1. **Draft.** Take turns picking racers until everyone has 4. The order
   reverses each round, so whoever picks last picks twice in a row.
2. **Line up.** Before each race, everyone secretly picks one of their racers.
   Each racer runs once. The lowest score goes first.
3. **Race.** On your turn, roll and move. After rolling you can keep it, spend
   a snack 🍪 to reroll (as often as you have snacks), or use your racer's power.
4. The race ends when three racers are home, or only one is still running.
   After 4 races, every 3 leftover snacks are worth a point, and the highest
   score wins. Race wins break ties.

| Race | Room | 1st | 2nd | 3rd |
|---|---|---|---|---|
| 1 | Living Room | 5 | 3 | 1 |
| 2 | Kitchen | 6 | 3 | 1 |
| 3 | Laundry Room | 7 | 4 | 2 |
| 4 | Back Porch | 9 | 5 | 2 |

**Spaces** only count when your own move ends on them:
🍪 crumb: take a snack. 💨 fan: blown forward. 💦 spill: slide back.
💤 cushion: miss your next turn.

**Snacks:** you start with 2, can hold 6, and keep them between races.

**Strays:** with 2 or 3 players, undrafted racers join until there are 4 on
the track. They play themselves and can take places (and points) from you.

## Run

```sh
cargo run --release          # or PORT=8080 cargo run --release
```

- **TV**: `http://<your-lan-ip>:3500/`
- **Players**: `http://<your-lan-ip>:3500/play`, or scan the QR code on the TV.

Everyone has to be on the same network.

The TV is the host, and so is the first player to join. **Play for them**
makes a move for whoever the game is waiting on. In the lobby, click a player's
name on the TV to remove them.

## Saving

The game saves to `couch-runners-save.json` (in the folder you run from) after
every change, and picks up from there next time. Use another file with
`SAVE_FILE=friday.json`. A save that can't be read is renamed to `*.json.bad`.

Phones remember their seat. If one dies, open `/play` on another device and tap
**I'm <name>**.

## Windows

Same as Couch Libs and Couch Hex: a single exe with a tray icon. Building it
from Linux needs MinGW-w64.

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

## How it works

- `src/racers.rs`: the 24 racers and their card text.
- `src/tracks.rs`: the four rooms and what they pay.
- `src/game.rs`: all the rules, including what each power does. Actions go
  through `Game::apply`; `Game::tick` moves the strays; `Game::view` builds the
  JSON each screen gets. Everything that happens in a race is also an `Event`,
  which the TV plays back one at a time.
- `src/main.rs`: axum web server, one WebSocket per screen, and autosave.
- `static/`: plain HTML/JS/CSS, compiled into the binary, so **rebuild after
  editing them**.

## Test

```sh
cargo test --release
cargo test --release balance -- --ignored --nocapture   # win rate per racer
```

The first plays 400 full games with random bots, and checks powers one by one.
The second prints how often each racer wins compared to an even share (1.00x),
for tuning powers.

## License

GPL-3.0. See [LICENSE](LICENSE).
