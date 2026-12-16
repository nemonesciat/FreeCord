use freecord::{Game, Order, RULES, Replay};
fn game() -> Game {
    Game::new(&["alice".into(), "bob".into()], 0).unwrap()
}
fn play(g: &mut Game, s: usize, actions: &[&str]) {
    for action in actions.iter().chain([&"ready"]) {
        let rev = g.players[s].revision;
        g.edit(["alice", "bob"][s], rev, action, 1).unwrap();
    }
}
#[test]
fn fixture_matches_simulation() {
    let mut g = game();
    play(&mut g, 0, &["north", "west", "north"]);
    play(&mut g, 1, &[]);
    assert!(g.resolve(1));
    let expected: Replay = serde_json::from_str(include_str!("../fixtures/replay.json")).unwrap();
    assert_eq!(g.replays[0], expected);
    assert_eq!(g.players[0].at, 17);
    play(&mut g, 0, &["beacon"]);
    play(&mut g, 1, &[]);
    assert!(g.resolve(2));
    assert_eq!((g.players[0].stores, g.players[0].score), (4, 4));
}
#[test]
fn hidden_activity_never_changes_rival_replay() {
    let mut a = game();
    let mut b = game();
    play(&mut a, 1, &["north", "west", "survey"]);
    play(&mut b, 1, &[]);
    for g in [&mut a, &mut b] {
        play(g, 0, &[]);
        g.resolve(1);
    }
    assert_eq!(a.replays[0], b.replays[0]);
    assert_ne!(a.replays[1], b.replays[1]);
    assert!(a.replays[0].frames.iter().all(|f| f.tiles[176].is_none()));
}
#[test]
fn draft_is_private_and_revision_checked() {
    let mut g = game();
    assert!(g.edit("eve", 0, "ready", 0).is_err());
    g.edit("alice", 0, "north", 0).unwrap();
    assert!(g.edit("alice", 0, "north", 0).is_err());
    assert_eq!(g.players[0].at, 48);
    g.edit("alice", 1, "undo", 0).unwrap();
    play(&mut g, 0, &["west"]);
    assert!(g.edit("alice", 4, "undo", 0).is_err());
    assert!(!g.resolve(10));
}
#[test]
fn deadline_only_runs_locked_orders_and_final_turn_once() {
    let mut g = game();
    g.edit("alice", 0, "north", 0).unwrap();
    play(&mut g, 1, &["north"]);
    let due = g.deadline;
    assert!(g.resolve(due));
    assert!(!g.resolve(due));
    assert_eq!((g.players[0].at, g.players[1].at), (48, 161));
    for _ in 1..RULES.turns {
        assert!(g.resolve(g.deadline));
    }
    assert!(g.finished);
    assert!(!g.resolve(u64::MAX));
    assert_eq!(g.players[0].score, RULES.turns);
}
#[test]
fn building_conflict_rotates_and_does_not_charge_loser() {
    for turn in [1, 2] {
        let mut g = game();
        g.turn = turn;
        for p in &mut g.players {
            p.stores = 5;
            p.at = 112;
            p.draft = vec![Order::Settle, Order::West];
            p.locked = true;
        }
        g.resolve(2);
        let winner = (turn - 1) as usize;
        assert_eq!(g.players[winner].at, 111);
        assert_eq!(g.players[1 - winner].at, 112);
        assert_eq!(g.players[1 - winner].stores, 7);
    }
}
#[test]
fn unknown_sea_can_only_be_last_step() {
    let g = game();
    let d = [Order::North; 3];
    assert_eq!(g.preview(0, &d), Some(3));
    assert_eq!(g.preview(0, &[Order::North; 4]), None);
    let mut g = g;
    play(&mut g, 0, &["north", "north", "north"]);
    play(&mut g, 1, &[]);
    g.resolve(1);
    assert_eq!(g.players[0].at, 18);
    assert!(g.players[0].report.contains("blocked"));
}
#[test]
fn all_four_starts_have_equal_income() {
    let mut g = Game::new(&["a".into(), "b".into(), "c".into(), "d".into()], 0).unwrap();
    assert!(g.resolve(g.deadline));
    for (s, p) in g.players.iter().enumerate() {
        assert_eq!(p.stores, 6);
        assert_eq!(g.frame(s).tiles[p.at].as_ref().unwrap().terrain, "meadow");
    }
}
