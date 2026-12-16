# Renderer handoff

Start with [the sample turn](fixtures/replay.json). It shows seat 0 moving north, west, north from its settlement onto a coastal ridge. Regenerate it with `cargo run --locked --example replay`. The Rust structs in src/replay.rs are the source of truth.

## Schema 1

- One Replay belongs to one seat and one resolved turn. Seat numbers start at zero. There are no Discord IDs in the payload.
- Frames are ordered from the start of the turn through the end of each simultaneous order slot. Holds can yield identical frames. Use the final frame for a still. Use the sequence for a GIF. Timing, camera, art and projection are renderer choices.
- Width and height count tiles. Index = y × width + x. Origin is northwest, east increases x, south increases y. No wrapping. Frame.scout is the viewer's tile index.
- Each frame has width × height entries in tiles. Null means unexplored. Never fill those entries from a different seat. Non-null terrain is meadow, grove, ridge or sea.
- visible=false means last known terrain and structure as of last_seen (one-based turn), with no scouts. Draw it dimmed. A visible tile can have several scouts listed by seat and an optional building containing owner (seat) and kind (settle or beacon). The viewer also appears in scouts.
- Keep each seat's media private. Never send a serialized Game or database to the renderer. Cache by campaign, seat, turn, view and renderer version.

The renderer is intentionally separate. A Rust renderer can accept &Replay and return encoded bytes, or a standalone program can consume the JSON fixture. No image library or process interface is required yet.
The storage adapter exposes `Store::replay_for(channel, user)` for a verified interaction. It returns an owned replay or None. Release the storage lock before encoding media.
