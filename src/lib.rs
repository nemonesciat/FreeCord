//! FreeCord multiplayer strategy game.
pub mod board;
pub mod discord;
pub mod game;
pub mod iso;
pub mod replay;
pub mod rules;
pub mod store;
pub use board::WIDTH;
pub use game::{Game, Player};
pub use replay::{Building, Frame, Order, Replay, Tile};
pub use rules::RULES;
