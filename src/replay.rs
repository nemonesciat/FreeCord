//! Stable renderer-facing types. Never send a full Game to the renderer.
use serde::{Deserialize, Serialize};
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
