//! Native Discord interactions. Private messages are updated in place.
use crate::store::{Result, Room, Store};
use crate::{Game, RULES, WIDTH};
use serde_json::{Value, json};
impl Store {
    pub fn handle(&mut self, request: &Value, now: u64) -> Result<Value> {
        let kind = request["type"].as_u64().unwrap_or_default();
        if kind == 1 {
            return Ok(json!({"type":1}));
        }
        let Some(channel) = request["channel_id"].as_str() else {
            return Ok(note("Open a server channel."));
        };
        let Some(user) = request["member"]["user"]["id"].as_str() else {
            return Ok(note("Open a server channel."));
        };
        let command = kind == 2 && request["data"]["name"] == "freecord";
        if !command && kind != 3 {
            return Ok(note("Unknown command."));
        }
        self.transaction(channel, |state| {
            interact(state, request, user, command, now)
        })
    }
}

fn interact(
    state: &mut Option<Room>,
    request: &Value,
    user: &str,
    command: bool,
    now: u64,
) -> Result<Value> {
    let mut room = match state.take() {
        Some(room) => room,
        None if command => Room {
            key: request["id"].as_str().ok_or("missing id")?.into(),
            users: vec![user.into()],
            game: None,
        },
        _ => return Ok(note("Open /freecord again.")),
    };
    if let Some(g) = &mut room.game {
        g.resolve(now);
    }
    let mut message = "";
    if !command {
        let custom = request["data"]["custom_id"].as_str().unwrap_or_default();
        let parts: Vec<_> = custom.split(':').collect();
        if parts.len() != 4 || parts[0] != room.key || parts[1] != user {
            *state = Some(room);
            return Ok(note("Open your own /freecord panel."));
        }
        let action = parts[3];
        if action == "refresh" {
            // The deadline check above already brought this panel up to date.
        } else if let Some(g) = &mut room.game {
            if g.finished && action == "new" && room.users[0] == user {
                room = Room {
                    key: request["id"].as_str().ok_or("missing id")?.into(),
                    users: vec![user.into()],
                    game: None,
                };
            } else if let Ok(rev) = parts[2].parse::<u64>()
                && let Err(e) = g.edit(user, rev, action, now)
            {
                message = e
            }
            if let Some(g) = &mut room.game {
                g.resolve(now);
            }
        } else {
            match action {
                "join" if room.users.len() < 4 && !room.users.iter().any(|u| u == user) => {
                    room.users.push(user.into())
                }
                "start" if room.users[0] == user && room.users.len() >= 2 => {
                    room.game = Some(Game::new(&room.users, now)?)
                }
                "leave" if room.users.iter().any(|u| u == user) => {
                    room.users.retain(|u| u != user);
                    if room.users.is_empty() {
                        return Ok(
                            json!({"type":7,"data":{"content":"Lobby closed.","components":[]}}),
                        );
                    }
                }
                _ => message = "Lobby changed.",
            }
        }
    }
    let reply = panel(&room, user, command, message);
    *state = Some(room);
    Ok(reply)
}
fn note(msg: &str) -> Value {
    json!({"type":4,"data":{"content":msg,"flags":64}})
}
fn panel(room: &Room, user: &str, command: bool, message: &str) -> Value {
    let seat = room.users.iter().position(|u| u == user);
    let mut rows = vec![];
    let revision = room
        .game
        .as_ref()
        .and_then(|g| seat.map(|s| g.players[s].revision.to_string()))
        .unwrap_or("lobby".into());
    let button = |action: &str, label: &str| json!({"type":2,"style":if action=="ready"||action=="start"{3}else{2},"label":label,"custom_id":format!("{}:{user}:{revision}:{action}",room.key)});
    let mut row = |items: Vec<Value>| rows.push(json!({"type":1,"components":items}));
    let mut text = if let Some(g) = &room.game {
        let scores = g
            .players
            .iter()
            .map(|p| {
                format!(
                    "<@{}> · {} pts {}",
                    p.id,
                    p.score,
                    if p.locked { "✓" } else { "" }
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        if g.finished {
            if room.users[0] == user {
                row(vec![button("new", "New lobby")])
            }
            let best = g.players.iter().map(|p| p.score).max().unwrap();
            let winners = g
                .players
                .iter()
                .filter(|p| p.score == best)
                .map(|p| format!("<@{}>", p.id))
                .collect::<Vec<_>>()
                .join(", ");
            format!("**First Tide complete** · Winners {winners}\n{scores}")
        } else if let Some(s) = seat {
            let p = &g.players[s];
            let i = g.preview(s, &p.draft).unwrap_or(p.at);
            let tile = p.memory[i]
                .as_ref()
                .map_or("unexplored", |t| t.terrain.as_str());
            if !p.locked {
                row(vec![
                    button("survey", "Survey"),
                    button("north", "↑"),
                    button(
                        "settle",
                        &format!("Settle · {}", RULES.orders["settle"].stores),
                    ),
                ]);
                row(vec![
                    button("west", "←"),
                    button(
                        "beacon",
                        &format!("Beacon · {}", RULES.orders["beacon"].stores),
                    ),
                    button("east", "→"),
                ]);
                row(vec![
                    button("undo", "Undo"),
                    button("south", "↓"),
                    button("ready", "Ready"),
                ]);
            }
            row(vec![button("refresh", "Refresh")]);
            let status = if p.locked { "Locked" } else { "Draft" };
            format!(
                "**First Tide · {}/{}** · <t:{}:R>\n{scores}\nStores {} · Scout ({},{}) → ({},{}) {tile}\n{status} {:?}\n{}",
                g.turn,
                RULES.turns,
                g.deadline,
                p.stores,
                p.at % WIDTH,
                p.at / WIDTH,
                i % WIDTH,
                i / WIDTH,
                p.draft,
                p.report
            )
        } else {
            format!("Campaign underway.\n{scores}")
        }
    } else {
        let mut controls = vec![button("refresh", "Refresh")];
        if seat.is_none() && room.users.len() < 4 {
            controls.push(button("join", "Join"))
        }
        if seat.is_some() {
            controls.push(button("leave", "Leave"))
        }
        if room.users[0] == user && room.users.len() >= 2 {
            controls.push(button("start", "Start"))
        }
        row(controls);
        format!(
            "**First Tide lobby** · {}/4\n{}\nEveryone opens /freecord here. Host refreshes to start.",
            room.users.len(),
            room.users
                .iter()
                .map(|u| format!("<@{u}>"))
                .collect::<Vec<_>>()
                .join(" · ")
        )
    };
    if !message.is_empty() {
        text.push('\n');
        text.push_str(message)
    }
    let mut data = json!({"content":text,"components":rows,"allowed_mentions":{"parse":[]}});
    if command {
        data["flags"] = json!(64)
    }
    json!({"type":if command{4}else{7},"data":data})
}
