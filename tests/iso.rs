//! The isometric renderer draws every fixture frame and nothing the replay does not say.
use freecord::{Replay, iso};

fn fixture() -> Replay {
    serde_json::from_str(include_str!("../fixtures/replay.json")).expect("fixture parses")
}

fn draw(replay: &Replay, frame: usize) -> Vec<u8> {
    iso::pixels(replay, frame, 240, 180).expect("frame renders")
}

#[test]
fn every_fixture_frame_renders_deterministically() {
    let replay = fixture();
    for frame in 0..replay.frames.len() {
        let pixels = draw(&replay, frame);
        assert_eq!(pixels.len(), 240 * 180 * 3);
        assert_eq!(pixels, draw(&replay, frame));
    }
    assert!(iso::pixels(&replay, replay.frames.len(), 240, 180).is_none());
}

#[test]
fn malformed_dimensions_are_refused() {
    let mut replay = fixture();
    replay.width += 1;
    assert!(iso::pixels(&replay, 0, 240, 180).is_none());
}

#[test]
fn structure_owner_is_not_disclosed() {
    let replay = fixture();
    let mut other = replay.clone();
    for frame in &mut other.frames {
        for tile in frame.tiles.iter_mut().flatten() {
            if let Some(building) = &mut tile.building {
                building.owner = 3;
            }
        }
    }
    assert_eq!(draw(&replay, 0), draw(&other, 0));
}

#[test]
fn scouts_on_remembered_tiles_are_not_drawn() {
    let mut replay = fixture();
    let tile = replay.frames[0]
        .tiles
        .iter_mut()
        .flatten()
        .find(|t| t.scouts.is_empty() && t.building.is_none())
        .expect("an empty known tile");
    tile.visible = false;
    let before = draw(&replay, 0);
    let tile = replay.frames[0]
        .tiles
        .iter_mut()
        .flatten()
        .find(|t| !t.visible)
        .unwrap();
    tile.scouts.push(1);
    assert_eq!(before, draw(&replay, 0));
}

#[test]
fn a_turn_encodes_as_a_gif() {
    let mut replay = fixture();
    replay.frames.truncate(2);
    let gif = iso::gif(&replay).expect("turn animates");
    assert!(gif.starts_with(b"GIF89a"));
    replay.frames.clear();
    assert!(iso::gif(&replay).is_none());
}
