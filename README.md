# FreeCord

A turn-based island strategy game played through native Discord buttons. Two to four players explore, found settlements and light coastal beacons. Everyone drafts up to three orders and locks them with **Ready**. The highest score after 24 turns wins.

**Renderer development** · [Handoff](RENDERER.md) · [Sample JSON](fixtures/replay.json) · [Rust types](src/replay.rs)

**Backend development** · [Contributing](CONTRIBUTING.md) · [Playtest rules](DESIGN.md) · [Discord setup](docs/discord.md)

## Run locally

Install stable Rust with Cargo. SQLite is bundled and needs a C compiler. On Windows use the MSVC C++ build tools. No Discord credentials are needed for the simulation or tests.

```sh
cargo test --locked
cargo run --locked --example replay
```

The example resolves a two-player turn and prints one player's four frames. The tests also simulate a Discord lobby, private orders, a restart and a deadline.

## Playtest status

The Rust server handles signed interactions, lobbies, private text panels, draft orders, simultaneous resolution, fog of war, scoring, SQLite saves and per-seat replay data. The map renderer and Discord image uploads are still open. No hosted service is provided.

Once configured, run `/freecord` in one guild channel. The first player hosts. Friends open the same command and choose **Join**. The host selects **Refresh** then **Start**. Use arrows to queue steps, **Undo** to remove an order and **Ready** to commit. A scout starts at a settlement. Try moving north, west, north from seat zero to reach a coastal ridge. Build a beacon next turn.

Panels are private. Reopen the command or select **Refresh** for updates from other players. Each channel holds one campaign. A finished campaign can be replaced by its host.
