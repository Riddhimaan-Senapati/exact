//! The publisher and the packed toolchain use the same reader binaries.

pub const ATOM_HANDLES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/atom-handles.wasm"));
pub const ATOM_MOVES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/atom-moves.wasm"));
pub const ATOMS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/atoms.wasm"));
pub const EDITOR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/editor.wasm"));
pub const EDITOR_READ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/editor-read.wasm"));
pub const HANDLES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/handles.wasm"));
pub const HANDLES_READ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/handles-read.wasm"));
pub const LINKS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/links.wasm"));
pub const MAPPED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/mapped.wasm"));
pub const MOVES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/moves.wasm"));
pub const MOVES_READ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/moves-read.wasm"));
pub const PLAIN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/plain.wasm"));
pub const READ_ATOMS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/read-atoms.wasm"));
pub const READER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/reader.wasm"));
