//! FINAL FANTASY X-2's side of the shared runtime.
//!
//! The two games run the same script machine and largely the same natives, but an id shared by both is no proof: FFX's
//! implementation serves FFX-2 only where the original's code was compared and found equal ([`same_natives`]), or was
//! read and differs in nothing but a rule of certain scenes ([`natives`]). Every other native is missing here, and
//! says so when a script calls it. Values the runtime needs from the game are [`crate::rules::Rules`].

pub mod natives;
mod same_natives;
pub mod start;
