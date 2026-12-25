//! The simulation worker (docs/design/simulation.md, section 4.2): CalculiX's solver, `ccx`,
//! run on a deck in a directory the core made, and what it printed and wrote sent back. `ccx`
//! is a program of its own beside Silico's workers, so this crate links no C, C++, or Fortran.
//! It takes bytes and gives bytes, and decides nothing: the core made the deck, set the time
//! and the memory it may take, and judges the answer.

mod memory;
mod program;
pub mod worker;
