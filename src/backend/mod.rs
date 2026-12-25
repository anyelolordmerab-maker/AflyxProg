//! Aflyx-owned native backend architecture. Machine emission is experimental and subset-limited.
pub mod lir;
pub mod select;
pub mod target;
pub mod regalloc;
pub mod frame;
pub mod encode;
pub mod object_writer;
