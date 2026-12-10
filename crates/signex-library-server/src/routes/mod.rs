//! HTTP route modules — split by resource.
//!
//! The DBLib row tier lives in `routes::rows`; the symbol, footprint and
//! sim routes are `routes::primitives`, one generic router per kind. The
//! shared `ApiError` envelope lives in `routes::error` so every
//! module can sit on the same status-code → JSON-body contract.
//! Edit locks for rows and primitives are `routes::locks`.

pub mod error;
pub mod locks;
pub mod primitives;
pub mod rows;
pub mod tables;
