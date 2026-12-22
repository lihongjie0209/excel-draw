//! Execute trusted workbook modules once, then project to JSON or native XLSX.
//! No JS runtime or subprocess is needed after constructing a document.
mod calculate;
mod layout;
mod session;
pub use session::Session;
mod validation;
pub use validation::*;
mod codec;
mod document;
pub mod error;
mod runtime;
mod transform;
pub use codec::reverse;
pub use document::Document;
pub use error::Error;
pub use runtime::Project;
pub type Result<T> = std::result::Result<T, Error>;

pub mod ir {
    pub use crate::{IrEnvelope, Node};
}
