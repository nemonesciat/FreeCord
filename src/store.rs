//! SQLite transactions and deadline recovery.
use crate::Game;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::error::Error;
pub(crate) type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Serialize, Deserialize)]
pub(crate) struct Room {
    pub(crate) key: String,
    pub(crate) users: Vec<String>,
    pub(crate) game: Option<Game>,
}
pub struct Store(Connection);
impl Store {
    /// Fetch a private turn for an authenticated Discord user. Nothing is
    /// returned for a spectator, missing room, or a game without a prior turn.
    pub fn replay_for(&self, channel: &str, user: &str) -> Result<Option<crate::Replay>> {
        let row: Option<String> = self
            .0
            .query_row("SELECT room FROM rooms WHERE channel=?", [channel], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(raw) = row else { return Ok(None) };
        let room: Room = serde_json::from_str(&raw)?;
        let Some(game) = room.game else {
            return Ok(None);
        };
        let Some(seat) = game.players.iter().position(|p| p.id == user) else {
            return Ok(None);
        };
        Ok(game.replays.into_iter().find(|r| r.seat == seat))
    }

    /// The animation belonging on a user's panel, with a filename that changes exactly when
    /// the picture does. Before the first turn resolves this is the opening position.
    pub fn media_for(&self, channel: &str, user: &str) -> Result<Option<(String, crate::Replay)>> {
        let row: Option<String> = self
            .0
            .query_row("SELECT room FROM rooms WHERE channel=?", [channel], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(raw) = row else { return Ok(None) };
        let room: Room = serde_json::from_str(&raw)?;
        let Some(game) = room.game else {
            return Ok(None);
        };
        let Some(seat) = game.players.iter().position(|p| p.id == user) else {
            return Ok(None);
        };
        let replay = match game.replays.iter().find(|r| r.seat == seat) {
            Some(replay) => replay.clone(),
            None => crate::Replay {
                schema: 1,
                width: crate::WIDTH,
                height: crate::WIDTH,
                seat,
                turn: 0,
                frames: vec![game.frame(seat)],
            },
        };
        let name = format!("first-tide-{}-s{seat}-t{}.gif", room.key, replay.turn);
        Ok(Some((name, replay)))
    }

    pub fn open(path: &str) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS rooms(channel TEXT PRIMARY KEY, room TEXT NOT NULL, deadline INTEGER);")?;
        Ok(Self(db))
    }
    pub fn tick(&mut self, now: u64) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let rows = tx
            .prepare("SELECT channel,room FROM rooms WHERE deadline<=?")?
            .query_map([now], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (channel, state) in rows {
            let mut room: Room = serde_json::from_str(&state)?;
            if let Some(g) = &mut room.game {
                g.resolve(now);
            }
            save(&tx, &channel, &room)?;
        }
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn transaction<T>(
        &mut self,
        channel: &str,
        change: impl FnOnce(&mut Option<Room>) -> Result<T>,
    ) -> Result<T> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let state: Option<String> = tx
            .query_row("SELECT room FROM rooms WHERE channel=?", [channel], |r| {
                r.get(0)
            })
            .optional()?;
        let mut room = state.map(|raw| serde_json::from_str(&raw)).transpose()?;
        let result = change(&mut room)?;
        if let Some(r) = room {
            save(&tx, channel, &r)?
        } else {
            tx.execute("DELETE FROM rooms WHERE channel=?", [channel])?;
        }
        tx.commit()?;
        Ok(result)
    }
}
fn save(db: &Connection, channel: &str, room: &Room) -> Result<()> {
    let due = room
        .game
        .as_ref()
        .filter(|g| !g.finished)
        .map(|g| g.deadline);
    db.execute(
        "INSERT OR REPLACE INTO rooms VALUES(?,?,?)",
        params![channel, serde_json::to_string(room)?, due],
    )?;
    Ok(())
}
