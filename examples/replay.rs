use freecord::Game;
fn main() {
    let mut game = Game::new(&["one".into(), "two".into()], 0).unwrap();
    for (rev, action) in ["north", "west", "north", "ready"].iter().enumerate() {
        game.edit("one", rev as u64, action, 1).unwrap();
    }
    game.edit("two", 0, "ready", 1).unwrap();
    assert!(game.resolve(1));
    println!(
        "{}",
        serde_json::to_string_pretty(&game.replays[0]).unwrap()
    );
}
