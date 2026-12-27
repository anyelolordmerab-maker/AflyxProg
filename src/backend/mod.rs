//! Aflyx-owned native backend architecture. Machine emission is experimental and subset-limited.
pub mod abi;
pub mod encode;
pub mod frame;
pub mod lir;
pub mod object_writer;
pub mod parallel_copy;
pub mod regalloc;
pub mod select;
pub mod target;
