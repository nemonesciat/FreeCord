use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rules {
    pub turns: u32,
    pub deadline_hours: u64,
    pub orders_per_turn: usize,
    pub max_settlements: usize,
    pub starting_stores: u32,
    pub vision_radius: usize,
    pub orders: BTreeMap<String, OrderRule>,
    pub points_per_turn: BTreeMap<String, u32>,
    pub terrain: BTreeMap<String, TileRule>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderRule {
    stores: u32,
    #[serde(default)]
    radius: usize,
    #[serde(default)]
    min_distance: usize,
}
#[derive(Deserialize)]
pub struct TileRule {
    passable: bool,
    #[serde(rename = "yield")]
    income: u32,
}
pub static RULES: LazyLock<Rules> =
    LazyLock::new(|| serde_json::from_str(include_str!("../rules/first-tide.json")).unwrap());
pub const WIDTH: usize = 15;
const AREA: usize = WIDTH * WIDTH;
const STARTS: [usize; 4] = [48, 176, 56, 168];
const QUARTER: [&str; 8] = [
    "~~~~~~~~", "~~rggg~~", "~gggfggr", "~ggffggg", "~gfgggff", "~gggfggg", "~~ggfgfg", "~rggfggg",
];
fn terrain(i: usize) -> &'static str {
    let mirror = |v: usize| v.min(WIDTH - 1 - v);
    match QUARTER[mirror(i / WIDTH)].as_bytes()[mirror(i % WIDTH)] {
        b'g' => "meadow",
        b'f' => "grove",
        b'r' => "ridge",
        _ => "sea",
    }
}
fn dist(a: usize, b: usize) -> usize {
    (a % WIDTH).abs_diff(b % WIDTH) + (a / WIDTH).abs_diff(b / WIDTH)
}
#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    North,
    East,
    South,
    West,
    Settle,
    Beacon,
    Survey,
}
#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Building {
    pub owner: usize,
    pub kind: Order,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Tile {
    pub terrain: String,
    pub building: Option<Building>,
    pub last_seen: u32,
    pub visible: bool,
    pub scouts: Vec<usize>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Frame {
    pub scout: usize,
    pub tiles: Vec<Option<Tile>>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Replay {
    pub schema: u8,
    pub width: usize,
    pub height: usize,
    pub seat: usize,
    pub turn: u32,
    pub frames: Vec<Frame>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Player {
    pub id: String,
    pub at: usize,
    pub stores: u32,
    pub score: u32,
    pub draft: Vec<Order>,
    pub locked: bool,
    pub revision: u64,
    pub report: String,
    memory: Vec<Option<Tile>>,
    survey: Vec<usize>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Game {
    pub turn: u32,
    pub deadline: u64,
    pub finished: bool,
    pub players: Vec<Player>,
    buildings: BTreeMap<usize, Building>,
    pub replays: Vec<Replay>,
}

impl Game {
    pub fn new(ids: &[String], now: u64) -> Result<Self, &'static str> {
        if !(2..=4).contains(&ids.len())
            || ids
                .iter()
                .enumerate()
                .any(|(i, id)| id.is_empty() || ids[..i].contains(id))
        {
            return Err("Choose two to four different players.");
        }
        let mut g = Game {
            turn: 1,
            deadline: now + RULES.deadline_hours * 3600,
            finished: false,
            players: vec![],
            buildings: BTreeMap::new(),
            replays: vec![],
        };
        for (s, id) in ids.iter().enumerate() {
            let at = STARTS[s];
            g.players.push(Player {
                id: id.clone(),
                at,
                stores: RULES.starting_stores,
                score: 0,
                draft: vec![],
                locked: false,
                revision: 0,
                report: String::new(),
                memory: vec![None; AREA],
                survey: vec![],
            });
            g.buildings.insert(
                at,
                Building {
                    owner: s,
                    kind: Order::Settle,
                },
            );
        }
        g.observe();
        Ok(g)
    }

    fn observe(&mut self) {
        for s in 0..self.players.len() {
            let p = &self.players[s];
            let sources: Vec<_> = self
                .buildings
                .iter()
                .filter(|(_, b)| b.owner == s)
                .map(|(&i, _)| i)
                .chain([p.at])
                .collect();
            let tiles = (0..AREA)
                .map(|i| {
                    if sources.iter().any(|&j| dist(i, j) <= RULES.vision_radius)
                        || p.survey
                            .iter()
                            .any(|&j| dist(i, j) <= RULES.orders["survey"].radius)
                    {
                        Some(Tile {
                            terrain: terrain(i).into(),
                            building: self.buildings.get(&i).copied(),
                            last_seen: self.turn,
                            visible: true,
                            scouts: self
                                .players
                                .iter()
                                .enumerate()
                                .filter_map(|(k, q)| (q.at == i).then_some(k))
                                .collect(),
                        })
                    } else {
                        p.memory[i].clone().map(|mut t| {
                            t.visible = false;
                            t.scouts.clear();
                            t
                        })
                    }
                })
                .collect();
            self.players[s].memory = tiles;
        }
    }
    pub fn frame(&self, s: usize) -> Frame {
        Frame {
            scout: self.players[s].at,
            tiles: self.players[s].memory.clone(),
        }
    }
    fn apply(&mut self, s: usize, o: Order, planning: bool) -> bool {
        use Order::*;
        let p = &mut self.players[s];
        let i = p.at;
        match o {
            Survey => p.survey.push(i),
            Settle | Beacon => {
                let cost = RULES.orders[if o == Settle { "settle" } else { "beacon" }].stores;
                if p.stores < cost || self.buildings.contains_key(&i) {
                    return false;
                }
                let towns: Vec<_> = self
                    .buildings
                    .iter()
                    .filter(|(_, b)| b.kind == Settle && b.owner == s)
                    .map(|(&j, _)| j)
                    .collect();
                if o == Settle {
                    if !matches!(terrain(i), "meadow" | "grove")
                        || towns.len() >= RULES.max_settlements
                        || self.buildings.iter().any(|(&j, b)| {
                            b.kind == Settle && dist(i, j) < RULES.orders["settle"].min_distance
                        })
                    {
                        return false;
                    }
                } else if terrain(i) != "ridge"
                    || !towns.iter().any(|&j| dist(i, j) <= 3)
                    || !(0..AREA).any(|j| {
                        dist(i, j) == 1
                            && (!planning || p.memory[j].is_some())
                            && terrain(j) == "sea"
                    })
                {
                    return false;
                }
                p.stores -= cost;
                self.buildings.insert(i, Building { owner: s, kind: o });
            }
            _ => {
                let j = match o {
                    North => i.checked_sub(WIDTH),
                    West => i.checked_sub(1),
                    East => Some(i + 1),
                    South => Some(i + WIDTH),
                    _ => unreachable!(),
                };
                let Some(j) = j.filter(|&j| j < AREA && dist(i, j) == 1) else {
                    return false;
                };
                if !(planning && p.memory[j].is_none()) && !RULES.terrain[terrain(j)].passable {
                    return false;
                }
                p.at = j;
            }
        }
        true
    }
    pub fn preview(&self, s: usize, draft: &[Order]) -> Option<usize> {
        let mut sim = self.clone();
        sim.buildings = self.players[s]
            .memory
            .iter()
            .enumerate()
            .filter_map(|(i, t)| Some((i, t.as_ref()?.building?)))
            .collect();
        for &o in draft {
            if sim.players[s].memory[sim.players[s].at].is_none() || !sim.apply(s, o, true) {
                return None;
            }
        }
        Some(sim.players[s].at)
    }
    pub fn edit(
        &mut self,
        id: &str,
        revision: u64,
        action: &str,
        now: u64,
    ) -> Result<(), &'static str> {
        let s = self
            .players
            .iter()
            .position(|p| p.id == id)
            .ok_or("Not a player.")?;
        let p = &self.players[s];
        if self.finished || now >= self.deadline || p.locked || revision != p.revision {
            return Err("Turn locked or panel outdated.");
        }
        match action {
            "ready" => self.players[s].locked = true,
            "undo" => {
                self.players[s].draft.pop().ok_or("Nothing to undo.")?;
            }
            _ => {
                if p.draft.len() >= RULES.orders_per_turn {
                    return Err("Order limit reached.");
                }
                let order = serde_json::from_value(serde_json::Value::String(action.into()))
                    .map_err(|_| "Unknown order.")?;
                let mut draft = p.draft.clone();
                draft.push(order);
                self.preview(s, &draft)
                    .ok_or("Unavailable here. Check terrain, stores and distance.")?;
                self.players[s].draft = draft;
            }
        }
        self.players[s].revision += 1;
        Ok(())
    }
    pub fn resolve(&mut self, now: u64) -> bool {
        if self.finished || (now < self.deadline && !self.players.iter().all(|p| p.locked)) {
            return false;
        }
        let n = self.players.len();
        self.replays = (0..n)
            .map(|s| Replay {
                schema: 1,
                width: WIDTH,
                height: WIDTH,
                seat: s,
                turn: self.turn,
                frames: vec![self.frame(s)],
            })
            .collect();
        for p in &mut self.players {
            p.survey.clear();
            p.report = if p.locked {
                "Orders complete."
            } else {
                "Passed at deadline."
            }
            .into()
        }
        for slot in 0..RULES.orders_per_turn {
            for k in 0..n {
                let s = (self.turn as usize - 1 + k) % n;
                if self.players[s].locked
                    && let Some(o) = self.players[s].draft.get(slot).copied()
                    && !self.apply(s, o, false)
                {
                    self.players[s].report = format!("Order {} blocked. Rest cancelled.", slot + 1);
                    self.players[s].draft.clear()
                }
            }
            self.observe();
            for s in 0..n {
                let f = self.frame(s);
                self.replays[s].frames.push(f)
            }
        }
        for (&i, b) in &self.buildings {
            let p = &mut self.players[b.owner];
            if b.kind == Order::Settle {
                p.stores += RULES.terrain[terrain(i)].income;
                p.score += RULES.points_per_turn["settlement"]
            } else {
                p.score += RULES.points_per_turn["linkedBeacon"]
            }
        }
        for p in &mut self.players {
            p.draft.clear();
            p.locked = false;
            p.revision += 1
        }
        self.finished = self.turn == RULES.turns;
        if !self.finished {
            self.turn += 1;
            self.deadline = now + RULES.deadline_hours * 3600
        }
        true
    }
}
