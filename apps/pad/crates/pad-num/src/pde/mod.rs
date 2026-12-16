//! 편미분방정식: 1D 과도(선 방법 `numol`·`pdesolve`)와 2D 타원(`relax`·`multigrid`, faer 희소 기준해).

pub mod elliptic;
pub mod mol;

pub use elliptic::{multigrid, relax, stencil_direct};
pub use mol::{Bc, Bcf, Grid, MolSolution, Surface, numol, pdesolve};

#[cfg(test)]
mod tests;
