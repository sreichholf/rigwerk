//! ASIO is low latency.  WASAPI is the system host, plus REAL-style shared
//! and exclusive clock paths.  `output` picks which opens, and in what order.

pub mod asio;
pub mod output;
pub mod wasapi;
