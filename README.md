# FreeCord

An original, asynchronous island strategy game for Discord, written in Rust. Players explore, found settlements and connect coastal beacons in three orders per turn.

**Working on the map?** See [the renderer contract](RENDERER.md) and [sample replay](fixtures/replay.json).

Run `cargo run --locked --example replay` with stable Rust to simulate a two-player turn and emit a single player's view. Game balance lives in [First Tide](rules/first-tide.json).
