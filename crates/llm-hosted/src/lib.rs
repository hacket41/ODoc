//! `LlmClient` over http services. `client` does the talking; a [`Dialect`]
//! knows how one kind of API words its requests and replies.

mod anthropic;
pub mod client;
mod dialect;
mod openai;

pub use anthropic::Anthropic;
pub use dialect::{Dialect, End};
pub use openai::OpenAi;
