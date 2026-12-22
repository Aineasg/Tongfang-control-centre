//! The Control Centre: a background service that alone changes the hardware,
//! a window built with `egui`, and commands for shells.
//!
//! The window and the commands ask; the service does. They talk over a socket
//! (`protocol`), so what was asked keeps working with the window closed.

mod keyboard_stroke;
mod wheel;
pub mod app;
mod app_frame;
pub mod commands;
mod curve_rules;
pub mod idle_loop;
mod link;
pub mod messages;
mod news;
mod notice;
mod popup;
mod pages;
mod protocol;
pub mod service;
mod sync;
mod theme;
mod widgets;
