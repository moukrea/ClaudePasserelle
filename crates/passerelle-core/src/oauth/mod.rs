//! Provider OAuth flows. Each module is self-contained: it returns a token
//! bundle and the caller decides how to store and refresh it.

pub mod codebuddy;
pub mod copilot;
pub mod device;
pub mod grok;
pub mod mistral;
pub mod openai;
pub mod opencode;
