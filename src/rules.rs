//! First Tide balance configuration embedded at build time.
use serde::Deserialize;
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
    pub stores: u32,
    #[serde(default)]
    pub(crate) radius: usize,
    #[serde(default)]
    pub(crate) min_distance: usize,
}
#[derive(Deserialize)]
pub struct TileRule {
    pub(crate) passable: bool,
    #[serde(rename = "yield")]
    pub(crate) income: u32,
}
pub static RULES: LazyLock<Rules> =
    LazyLock::new(|| serde_json::from_str(include_str!("../rules/first-tide.json")).unwrap());
