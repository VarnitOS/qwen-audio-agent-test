# Codebase Review

## Architecture

### Module map
| Module | Responsibility |
|--------|---------------|
| `deck` | Card/Suit/Rank types, `Deck` (shoe), shuffle |
| `hand` | `Hand` value/state helpers |
| `dealer` | Dealer hand + `play()` loop |
| `rules` | `TableSettings`, payout/double/surrender math, file persistence |
| `currency` | `Bankroll` + session history, file persistence |
| `game` | **God-object**: game state machine + all I/O orchestration |
| `input` | Raw-mode key reads |
| `ui` | Terminal rendering |
| `main` | CLI arg parsing, bootstrapping |

### I/O coupling
`game.rs` is the main problem. Every phase method (`betting_phase`, `player_turn_phase`, `payout_phase`, …) calls `ui::render_*` and `input::read_action` inline. The state machine and the I/O are inseparable. There is no way to run the engine headlessly (for tests, replay, or a future HTTP handler) without the terminal.

---

## Correctness bugs

### CRITICAL

**1. Insurance gated on `late_surrender` flag (game.rs:180)**
```rust
if self.dealer.shows_ace() && self.insurance_bet.is_none() && self.settings.late_surrender {
```
Insurance is an independent rule. `late_surrender = false` silently disables insurance even at a standard 6-deck shoe. These two settings are unrelated.

**2. Double-down bet never debited from bankroll (game.rs:291)**
`hand.bet *= 2` happens, `can_bet(hand_bet)` is checked, but `bankroll.add_loss` / credit is never called at double time. The extra bet exists only on the `hand.bet` field. Payout math then uses `hand.bet` (doubled), so the *net* is correct, but the bankroll balance shown to the player during the hand is wrong (it still shows the pre-double balance). The same applies to split: a new `Hand::new(hand_bet)` is created but no bankroll debit happens.

**3. Insurance `Some(0)` sentinel is load-bearing (game.rs:195)**
`Some(0)` means "offered but declined", `None` means "not yet offered". This is a hidden invariant — `is_none()` is the offer guard but `> 0` is the bet guard. Any code that checks `insurance_bet.is_some()` will misclassify a declined insurance as "has an insurance bet". This needs an enum.

### MODERATE

**4. Date math is wrong (currency.rs:149-162)**
The manual epoch→date conversion ignores leap years and uses `days % 365 / 30` for month, producing wrong dates (e.g. 2026-12-07 prints as something wrong). Should use `chrono` or the `time` crate.

**5. `Bankroll::save().unwrap_or(())` swallows errors silently (game.rs:95, 486)**
If the config directory is not writable the bankroll is silently lost. At minimum `eprintln!` on error.

**6. Split aces one-card rule applied to new hand before it enters the loop**
`new_hand.stood = true` is set (game.rs:349) so the second split hand correctly gets one card and auto-stands. But `self.player_hands[self.active_hand].stood = true` is set at line 337 *before* the new card is added (line 330). The first split-ace hand gets a card then has `stood = true` already — this is correct in effect but the ordering is confusing.

**7. `payout_phase` calls `dealer.reveal_hole()` and `dealer_turn_phase` also calls it (game.rs:373, 383)**
`reveal_hole` is idempotent so this doesn't cause a bug, but it's redundant and confusing.

### MINOR

**8. `Game::state.clone()` in the loop (game.rs:71)**
`GameState` derives `Clone` and is cloned every iteration. Using `match &self.state` avoids the clone; trivial but clean.

**9. `Bankroll::add_win/add_loss` count multi-hand settled rounds as one hand**
`hands_played` is incremented once per payout call regardless of how many split hands settled.

**10. `can_split` only checks rank equality (hand.rs:75)**
Standard casino rules allow splitting any two 10-value cards (T-J, J-Q, etc.). The current code requires the same `Rank`, so J+Q cannot be split. Whether this is intentional or a bug depends on table rules; it should be a `TableSettings` flag.

---

## Determinism

**Non-deterministic RNG (deck.rs:146)**
```rust
let mut rng = rng(); // rand::thread_rng() under the hood
self.cards.shuffle(&mut rng);
```
`rand::rng()` in rand 0.9 is the thread-local RNG seeded from OS entropy. There is no way to seed it. A hand cannot be reproduced. **This is the primary blocker for the hand-history feature.**

No `shoe_id`, no `shoe_pos` tracking — the shoe is a plain `Vec<Card>` with a `dealt` counter.

---

## Rust quality

| Issue | Severity |
|-------|----------|
| `String` as the universal error type | Moderate — no structured error handling |
| `unwrap_or(())` on I/O operations | Acceptable for CLI |
| No `thiserror`/`anyhow` | Acceptable scope |
| `Deck::deal_initial` on `Dealer` exists but is never called (dealer.rs:23) | Dead code |
| `ui::print_colored` and `ui::print_separator` defined but never called | Dead code |
| `input::read_line_raw` defined but never called | Dead code |
| Test coverage: rules, hand eval, dealer AI covered. Game flow tests are mostly unit assertions with no actual `Game` execution | Gap |

---

## What this PR fixes

1. **Insurance bug** — decoupled from `late_surrender` (blocker for correctness)
2. **Non-deterministic RNG** — replaced with `rand_chacha` seeded shoe (blocker for feature)
3. **`insurance_bet` sentinel** — replaced with explicit enum

## Deferred to follow-up

- Bankroll debit at double/split time (needs careful UX consideration)
- Date math (`chrono`)
- `can_split` ten-value rule flag
- Dead code removal
- `hands_played` multi-hand counting
