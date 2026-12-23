//! Documents the gateway makes from an agent's plain content (specs/028
//! slice 3, FR-007): a PDF and a spreadsheet. The agent supplies text,
//! lists and tables, never a document's bytes.

pub mod font;
pub mod pdf;
pub mod xlsx;
