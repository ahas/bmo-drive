//! The clients of the other services this one calls, one module to each, holding only the calls this
//! service makes (`docs/api.md`, 「Calls this service makes」).

pub mod agency;
pub mod node;
pub mod receiver;
pub mod web;
