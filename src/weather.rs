//! Weather: retrieves and validates forecasts, converting provider-specific
//! responses into domain models. Platform-independent.

pub mod freshness;
pub mod model;
pub mod open_meteo;
