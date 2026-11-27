//! Platform-independent core of Slyy Haven. No dependencies, so it can be
//! fuzzed and size-checked on its own.

pub mod anthropic;
pub mod http;
pub mod json;
pub mod rpc;
pub mod sse;
