# Blackjack — Terminal CLI Game

A fully-featured Blackjack game that runs in your terminal, written in Rust with crossterm for ASCII card rendering and persistent bankroll tracking.

## Features

- Full ASCII card rendering with color (red for ♥♦, white for ♠♣)
- Complete Blackjack rule set: hit, stand, double down, split (up to 3 times), surrender, insurance
- Configurable table rules: num decks, payout ratios, double-down rules, etc.
- Persistent bankroll saved to `~/.config/blackjack/bankroll.json`
- Table settings persisted to `~/.config/blackjack/settings.toml`
- Session history (last 20 sessions viewable with `--history`)
- Raw keyboard input via crossterm — no Enter required during play

## Build Instructions

Requires Rust 1.70+ and Cargo.

```bash
# Debug build
cargo build

# Release build (optimized)
cargo build --release

# Install system-wide
cargo install --path .
```

## How to Run

```bash
# Via cargo
cargo run

# Via installed binary
blackjack

# Release binary directly
./target/release/blackjack
```

### CLI Options

```
Options:
      --history              Show last 20 session summaries and exit
      --reset                Reset bankroll to $1000 (prompts confirmation)
      --decks <N>            Set number of decks: 1, 2, 4, 6, or 8 (default: 6)
      --payout <TYPE>        Blackjack payout: 32 (3:2), 65 (6:5), ev (even) (default: 32)
      --min-bet <AMOUNT>     Set minimum bet (default: 10)
      --max-bet <AMOUNT>     Set maximum bet (default: 500)
  -h, --help                 Print help
  -V, --version              Print version
```

Examples:
```bash
blackjack --decks 2 --payout 65         # 2-deck game, 6:5 payout
blackjack --min-bet 25 --max-bet 1000   # Higher stakes table
blackjack --history                      # View session history
blackjack --reset                        # Reset bankroll
```

## Keybind Reference

### Betting Phase

| Key         | Action                        |
|-------------|-------------------------------|
| `↑`         | Increase bet by min_bet       |
| `↓`         | Decrease bet by min_bet       |
| `←`         | Halve current bet             |
| `→`         | Double current bet            |
| `Enter`/`Space` | Deal (confirm bet)        |
| `Q`         | Quit                          |

### Player Turn

| Key | Action                              |
|-----|-------------------------------------|
| `H` | Hit — take another card             |
| `S` | Stand — end your turn               |
| `D` | Double Down — double bet, one card  |
| `P` | Split — split a pair into two hands |
| `I` | Insurance — when dealer shows Ace   |
| `R` | Surrender — recover half bet        |
| `Q` | Quit to main menu                   |

## Table Rules (Defaults)

| Rule                  | Default     |
|-----------------------|-------------|
| Number of Decks       | 6           |
| Dealer Hits Soft 17   | Yes         |
| Blackjack Payout      | 3:2         |
| Double Down           | Any 2 cards |
| Double After Split    | Yes         |
| Re-split Aces         | No          |
| Late Surrender        | Yes         |
| Max Splits            | 3           |
| Min Bet               | $10         |
| Max Bet               | $500        |

## Running Tests

```bash
cargo test
```

All 78 tests cover hand evaluation, dealer AI, payouts, and game flow scenarios.

## Project Structure

```
src/
├── main.rs       — CLI entry, arg parsing (clap), dispatcher
├── game.rs       — game loop & state machine
├── deck.rs       — Card, Suit, Rank, Deck types + shuffle
├── hand.rs       — Hand type, soft/hard scoring, bust/blackjack detection
├── dealer.rs     — dealer AI (follow table rules)
├── rules.rs      — TableSettings struct, payout calculation
├── currency.rs   — Bankroll struct, JSON persistence
├── ui.rs         — terminal rendering with crossterm (ASCII cards)
├── input.rs      — raw keyboard input, keybind handling
└── lib.rs        — pub re-exports for integration tests

tests/
├── hand_eval.rs  — 19 hand evaluation tests
├── dealer_ai.rs  — 10 dealer AI tests
├── payouts.rs    — 9 payout calculation tests
└── game_flow.rs  — 16 game flow + rules tests
```
