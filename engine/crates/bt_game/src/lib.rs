//! Borrowed Time on our own engine: the town, the people, the run rules, menus and the platform layer.
//! Satire for adults (18+). Clean room: original code; nothing from other games.

pub mod input;
pub mod people;
pub mod player;
pub mod props;
pub mod run;
pub mod save;
pub mod settings;
pub mod town;
pub mod world;
pub mod game;
pub mod hud;
pub mod menu;
pub mod sound;
pub mod platform;
#[cfg(not(target_arch = "wasm32"))]
pub mod bot;
#[cfg(test)]
mod scenarios;
