//! Render isometric PNGs: every frame of the fixture, plus each seat after a scripted six turns.
//!
//! `cargo run --release --locked --example iso` writes to `rendered/iso/`.
use freecord::{Game, Replay, iso};
use std::{fs, time::Instant};

fn write(name: &str, replay: &Replay, frame: usize) -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let png = iso::png(replay, frame).ok_or("frame missing")?;
    let path = format!("rendered/iso/{name}.png");
    fs::write(&path, png)?;
    println!("{path}  {} ms", start.elapsed().as_millis());
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all("rendered/iso")?;
    let fixture: Replay = serde_json::from_str(include_str!("../fixtures/replay.json"))?;
    for frame in 0..fixture.frames.len() {
        write(&format!("turn1-frame{}", frame + 1), &fixture, frame)?;
    }
    let start = Instant::now();
    let gif = iso::gif(&fixture).ok_or("gif failed")?;
    fs::write("rendered/iso/turn1.gif", &gif)?;
    println!(
        "rendered/iso/turn1.gif  {} KB  {} ms",
        gif.len() / 1024,
        start.elapsed().as_millis()
    );
    let plans = [
        [
            ["north", "west", "north"],
            ["beacon", "survey", "south"],
            ["survey", "east", "east"],
            ["north", "north", "east"],
            ["survey", "north", "west"],
            ["east", "south", "survey"],
        ],
        [
            ["north", "north", "survey"],
            ["west", "north", "survey"],
            ["north", "east", "east"],
            ["survey", "south", "south"],
            ["west", "west", "survey"],
            ["north", "east", "survey"],
        ],
    ];
    let mut game = Game::new(&["one".into(), "two".into()], 0)?;
    for turn in 0..6 {
        for (seat, plan) in plans.iter().enumerate() {
            let id = game.players[seat].id.clone();
            for action in plan[turn].iter().chain(&["ready"]) {
                let _ = game.edit(&id, game.players[seat].revision, action, 1);
            }
        }
        assert!(game.resolve(1));
    }
    for (seat, replay) in game.replays.iter().enumerate() {
        write(
            &format!("turn6-seat{seat}"),
            replay,
            replay.frames.len() - 1,
        )?;
    }
    Ok(())
}
