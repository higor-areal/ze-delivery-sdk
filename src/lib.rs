#![doc = include_str!("../README.md")]
mod auth;
mod client;
mod error;
mod session;

pub use auth::{Auth, LoginOutcome};
pub use client::ZeClient;
pub use error::{NetworkKind, ZeApiError, ZeError};
pub use session::{Email, LoginChallenge, MfaCode, Session};
pub mod history;
pub mod orders;
pub mod shop;
pub use orders::Orders;
pub use shop::Shop;
