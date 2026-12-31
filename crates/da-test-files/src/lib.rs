//! Game files with made-up content, built when the tests run. The files have the structure
//! of the original files, so the readers and the engine treat them in the same way, but
//! the pictures, the texts and the maps are our own.
//!
//! - [`write`] makes the data file from a [`da_formats::GameData`]. It is the inverse of
//!   the reader: the tests with the original files write the original data again and compare
//!   the bytes.
//! - [`program`] makes a program file that has only the parts that the reader looks for.
//! - [`indy`] is a made-up game for Indiana Jones.

mod art;
pub mod indy;
pub mod program;
pub mod write;
