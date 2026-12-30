//! Platform-independent core of Slyy Haven. No dependencies, so it can be
//! fuzzed and size-checked on its own.

pub mod assist;
pub mod crypto;
pub mod grants;
pub mod http;
pub mod json;
pub mod link;
/// haven.v1 types, generated from the hub contract (B1). Do not edit by hand.
#[rustfmt::skip]
pub mod proto;
/// RACP v1 types, generated from the hub contract (B1). Do not edit by hand.
#[rustfmt::skip]
pub mod racp;
pub mod rpc;
pub mod ws;
