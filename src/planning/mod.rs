//! Capacity relaxation. Plans guide placement and need not be feasible.
mod greedy;
mod lagrangian;
pub use greedy::greedy;
pub use lagrangian::{lr, LrInput};
