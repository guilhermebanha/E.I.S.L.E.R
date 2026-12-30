//! # PCB Layout Format Registry & Auto-Detection
//!
//! Defines the clean [`BoardFormatParser`] trait so E.I.S.L.E.R. can auto-detect
//! supported PCB layout formats purely from magic bytes without hardcoding vendor
//! assumptions or external tools.

pub mod brd_bin;
pub mod brd_writer;

use crate::model::BoardModel;
use thiserror::Error;

/// Errors raised while detecting or decoding a PCB layout file.
#[derive(Debug, Error)]
pub enum ParseError {
    #[error("unrecognized or unsupported PCB layout format (magic: 0x{0:08X})")]
    UnsupportedFormat(u32),

    #[error("file is too small to contain a valid layout header ({0} bytes)")]
    TooSmall(usize),

    #[error("unexpected end of buffer at byte offset 0x{offset:X} while reading {context}")]
    UnexpectedEof { offset: usize, context: &'static str },

    #[error("encountered unknown binary record opcode 0x{opcode:02X} at offset 0x{offset:X}")]
    UnknownRecord { opcode: u8, offset: usize },

    #[error("invalid binary layout structure: {0}")]
    CorruptData(String),
}

/// Trait implemented by every clean-room boardview format parser in `eisler-core`.
pub trait BoardFormatParser {
    /// Human-readable name of the format family.
    fn format_name(&self) -> &'static str;

    /// Returns `true` if the leading bytes match this parser's magic signature.
    fn can_parse(&self, data: &[u8]) -> bool;

    /// Decodes the full byte buffer into a normalized [`BoardModel`].
    fn parse(&self, data: &[u8], board_name: &str, source_path: &str)
        -> Result<BoardModel, ParseError>;
}

/// Auto-detects the binary layout format of `data` and parses it into a [`BoardModel`].
pub fn parse_auto(
    data: &[u8],
    board_name: &str,
    source_path: &str,
) -> Result<BoardModel, ParseError> {
    if data.len() < 4 {
        return Err(ParseError::TooSmall(data.len()));
    }

    let brd_parser = brd_bin::BinaryBrdParser;
    if brd_parser.can_parse(data) {
        return brd_parser.parse(data, board_name, source_path);
    }

    let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    Err(ParseError::UnsupportedFormat(magic))
}
