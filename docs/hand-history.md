# Hand History — Design Reference

## Event model

Every action the engine takes emits one or more `Event` variants wrapped in an `Envelope { seq, event }`. Events are serde-serializable JSON objects with a `type` discriminant and `data` payload.

| Event | When emitted |
|-------|-------------|
| `HandStarted` | First event of every hand. Carries `hand_id`, `table_id`, `session_id`, `shoe_id`, `shoe_pos`, seats+bets, `schema_version`. |
| `CardDealt` | Each card deal (4 on initial deal, then one per hit/double/split/dealer draw). `to` is `Seat{seat,hand_index}` or `Dealer`. |
| `InsuranceOffered` | When dealer upcard is an Ace. |
| `InsuranceTaken` / `InsuranceDeclined` | Per-seat insurance response. |
| `PlayerAction` | Hit, Stand, Double, Split, or Surrender. Cards dealt after a Double/Split arrive as separate `CardDealt` events. |
| `DealerHoleRevealed` | Hole card flipped face-up. Always precedes `DealerDraw` events. |
| `DealerDraw` | Each dealer draw card. |
| `HandSettled` | Final event. Per-seat `outcome` + `net` + `insurance_net`. |

`seq` is 0-based within a hand. The store uses `(hand_id, seq)` as the primary key for `hand_events`.

## State machine API

```rust
// Drive forward (live play):
apply(state, command) -> Result<(TableState, Vec<Envelope>), EngineError>

// Drive backward (replay):
fold(state, &Envelope) -> TableState
replay(initial, &[Envelope]) -> Vec<TableState>  // one state per step
```

`apply` and `fold` are pure functions — no I/O, no global RNG, no side effects.

## Determinism and versioning

**Shoe seed**: each shoe is built with `rand_chacha::ChaCha8Rng` seeded from a 32-byte random seed. ChaCha8 is portable across platforms and Rust versions. The same seed always produces the same shuffle.

**`HandStarted.shoe_pos`**: records the shoe position at the moment the hand begins. Because the shoe persists across hands, `shoe_pos` lets you fast-forward to the exact starting point without replaying every prior hand.

**Replaying**: `fold()` does not call `shoe.deal()`. It reads cards directly from `CardDealt` events. The shoe in `TableState` during replay is structural context only. This means replay is fully self-contained from the event log — no shoe seed needed.

**`schema_version`**: currently `1`. Stored in `HandStarted` and in the `hands` table. When the event schema changes incompatibly, increment this. Readers should reject events with an unknown schema version.

## Crash semantics

Events are appended **one at a time** as they happen (`append_event` per envelope). `commit_hand` writes `ended_at` + summary in a single transaction. This means:

- **Normal completion**: all events present, `ended_at` set, `voided = 0`.
- **Crash mid-hand**: events present up to the crash point, `ended_at = NULL`, `voided = 0`.

On startup, call `store.void_incomplete_hands()`. This sets `voided = 1` on all rows where `ended_at IS NULL`. Voided hands are:
- **Not returned** by `list_hands` (excluded from player history and stats).
- **Still stored** in `hand_events` (preserved for debugging and audit).
- **Queryable directly** via `get_hand(hand_id)` if you have the ID.

We do not attempt crash recovery (resuming a mid-hand state) because:
1. Blackjack hands are short (< 30 seconds). Voiding is acceptable.
2. Recovery would require re-dealing from the shoe position, which risks exposing unseen cards to the player.

## Share slug

The share slug is the opaque **hand UUID** (`hand_id.to_string()`).

**Why not a content hash?**
- The shoe seed must not appear in the slug. The seed covers the entire shoe, so leaking it reveals future cards for every subsequent hand in that shoe.
- A content hash of events would not contain the seed directly, but it offers no advantage over a UUID for lookup purposes.
- The UUID is already 122 bits of randomness — unguessable.
- If tamper-evidence is needed in the future, add an HMAC over the event log signed with a server key. That is strictly stronger than a content hash and does not risk leaking shoe state.

**Export format** (`v: 1`):
```json
{ "v": 1, "hand_id": "...", "events": [...] }
```
The seed and shoe state are **intentionally omitted** from exports. For casino-grade audit, use the server-side `ShoeState` with the stored seed to verify the shuffle.

## Database schema

Three tables (migration 1):

```sql
hands(hand_id PK, table_id, session_id, shoe_id, schema_version,
      started_at, ended_at, voided, summary_json)

hand_seats(hand_id FK, player_id, seat, bet, net)
  INDEX: (player_id, hand_id)   -- fast player history queries

hand_events(hand_id FK, seq, type, payload JSON)
  PK: (hand_id, seq)
```

**Postgres readiness**: the `HandStore` trait is fully sync/trait-object-safe. A `PgStore` can implement it. When adding an async HTTP layer, wrap with `tokio::task::spawn_blocking` or switch to `sqlx` behind the same trait.

## Frontend consumption guide

### Listing a player's hands
```
list_hands(player_id, session_id=None, cursor=None, limit=20)
  → Vec<HandSummary>  (newest first)
```
For the next page, pass `cursor = Some(Cursor(last_item.ended_at))`.

### Fetching a full hand
```
get_hand(hand_id) → Option<HandRecord { summary, events }>
```

### Scrubbing replay (frame-by-frame)
```
replay(store, hand_id, settings) → Option<Vec<TableState>>
```
Returns one `TableState` per event. Index 0 = state after `HandStarted`. Last index = state after `HandSettled`. Map index → UI frame for a scrubber.

Key fields per frame:
- `state.dealer.cards` + `state.dealer.hole_hidden` — render dealer hand
- `state.seats[i].hands[j].cards` — render player hands
- `state.phase` — which UI panel to show (insurance, player action bar, results)

### WebSocket / streaming (future)
Emit each `Envelope` as a JSON message over a WebSocket as it is appended to the store. The client maintains a local `TableState` by applying `fold` client-side. The server never needs to send full state snapshots.

## Known limitations / next steps

- **HTTP layer**: not implemented. Add `axum` or `actix-web` routes: `GET /hands`, `GET /hands/:id`, `GET /hands/:id/replay`.
- **Postgres**: replace `SqliteStore` with a `sqlx`-based implementation behind the same trait.
- **Seed storage**: the shoe seed is in `ShoeState` (in-memory) but not persisted to the DB. For full replay from seed (not just from events), store `seed` in a `shoes` table keyed by `shoe_id`.
- **Multi-table / lobby**: `table_id` and `session_id` are present everywhere but not yet managed by a lobby layer.
