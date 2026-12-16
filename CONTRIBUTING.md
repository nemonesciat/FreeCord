# Working together

Use a short branch per change and a pull request against main. Include a small reproduction or a fixture for gameplay and rendering changes. Public visibility allows forks. Direct pushes require repository access.

| Module | Responsibility |
| --- | --- |
| src/board.rs | Fixed island layout, dimensions, start positions and distance |
| src/rules.rs and rules/first-tide.json | Embedded balance values and order costs |
| src/game.rs | Draft validation, turn resolution, visibility and scoring |
| src/replay.rs | Shared seat-specific frame contract |
| src/store.rs | SQLite transactions, room snapshots and due turns |
| src/discord.rs | Interaction routing and private button layouts |
| src/main.rs | Signed HTTP requests, process configuration and scheduler |
| examples/replay.rs and fixtures/ | Deterministic input for art and renderer work |
| tests/ | Gameplay and Discord integration scenarios |

## Renderer boundary

Start with [RENDERER.md](RENDERER.md). A renderer can live in a separate crate or module with its own assets. Consume Replay directly. Keep graphics dependencies outside the simulation. If a field is missing, add an example to the fixture and discuss the schema before changing it. Treat unknown tiles, remembered tiles and visible tiles distinctly.

## Before pushing

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Run `cargo run --locked --example replay > fixtures/replay.json` in a UTF-8 shell after an intentional fixture change. Review the diff. The regression test compares parsed frames, so formatting changes alone are harmless.

Pass time into the game. Keep network, rendering and wall-clock calls outside it. An order preview must use the player's knowledge. Never include a full game, Discord IDs or private drafts in renderer fixtures. Changes to serialized state need a migration plan before use on existing campaigns. The prototype stores one JSON snapshot per channel and retains only the last replay.
