#![doc = include_str!("../README.md")]
mod accept;
mod auth;
mod client;
mod error;
mod pickup;
mod session;
pub use pickup::{PickupCode, PickupDetails, PickupMessage, PickupOutcome};

pub use accept::AcceptOutcome;
pub use auth::{Auth, LoginOutcome};
pub use client::ZeClient;
pub use error::{NetworkKind, ZeApiError, ZeError};
pub use session::{Email, LoginChallenge, MfaCode, Session};
pub mod history;
pub mod orders;
pub mod products;
pub mod shop;
pub use orders::Orders;
pub use products::{ProductFilter, Products};
pub use shop::Shop;
