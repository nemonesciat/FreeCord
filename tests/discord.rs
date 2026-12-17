use freecord::store::Store;
use serde_json::{Value, json};
fn send(db: &mut Store, user: &str, button: &str, now: u64) -> Value {
    let req = json!({"type":if button.is_empty(){2}else{3},"id":"123","member":{"user":{"id":user}},"channel_id":"99","data":{"name":"freecord","custom_id":button}});
    db.handle(&req, now).unwrap()
}
#[test]
fn private_lobby_turn_and_restart() {
    let path = format!(
        "target/test-{}-{}.sqlite",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let mut db = Store::open(&path).unwrap();
    assert_eq!(db.handle(&json!({"type":1}), 0).unwrap(), json!({"type":1}));
    assert_eq!(send(&mut db, "1", "", 0)["data"]["flags"], 64);
    send(&mut db, "2", "123:2:lobby:join", 0);
    let panel = send(&mut db, "1", "123:1:lobby:start", 0);
    assert_eq!(panel["type"], 7);
    let (name, opening) = db.media_for("99", "1").unwrap().unwrap();
    assert_eq!(name, "first-tide-123-s0-t0.gif");
    assert_eq!(opening.frames.len(), 1);
    let north = panel["data"]["components"][0]["components"][1]["custom_id"]
        .as_str()
        .unwrap();
    assert_eq!(send(&mut db, "2", north, 0)["type"], 4);
    send(&mut db, "1", north, 0);
    assert!(
        send(&mut db, "1", north, 0)
            .to_string()
            .contains("outdated")
    );
    assert!(!send(&mut db, "2", "", 0).to_string().contains("North"));
    send(&mut db, "1", "123:1:1:ready", 0);
    drop(db);
    let mut db = Store::open(&path).unwrap();
    db.tick(86400).unwrap();
    db.tick(86400).unwrap();
    assert!(db.media_for("99", "spectator").unwrap().is_none());
    let (name, shown) = db.media_for("99", "1").unwrap().unwrap();
    assert_eq!(name, "first-tide-123-s0-t1.gif");
    assert_eq!(shown, db.replay_for("99", "1").unwrap().unwrap());
    assert!(db.replay_for("99", "spectator").unwrap().is_none());
    let replay = db.replay_for("99", "1").unwrap().unwrap();
    assert_eq!(replay.frames.last().unwrap().scout, 33);
    assert_eq!(db.replay_for("99", "2").unwrap().unwrap().seat, 1);
    let panel = send(&mut db, "1", "", 86400).to_string();
    assert!(panel.contains("2/24") && panel.contains("(3,2)"));
    drop(db);
    std::fs::remove_file(path).unwrap();
}
