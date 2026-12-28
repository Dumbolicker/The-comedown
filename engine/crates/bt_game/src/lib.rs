//! Borrowed Time on our own engine: the town, the people, the run rules, menus and the platform layer.
//! Satire for adults (18+). Clean room: original code; nothing from other games.

#[cfg(not(target_arch = "wasm32"))]
pub mod bot;
pub mod game;
pub mod hud;
pub mod input;
pub mod menu;
pub mod models;
pub mod people;
pub mod platform;
pub mod player;
pub mod props;
pub mod run;
pub mod save;
#[cfg(test)]
mod scenarios;
pub mod settings;
pub mod sound;
pub mod town;
pub mod world;
