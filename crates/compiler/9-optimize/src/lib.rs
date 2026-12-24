//! MIR-to-MIR optimizations, one module per pass. [`optimize`] runs them in order.
//!
//! They run after borrow checking, so errors point at the code as it was written,
//! and code that's never called is still checked. Every pass leaves valid MIR
//! behind, so each can be run, and tested, on its own.
//!
//! | Pass      | Does                                                           |
//! |-----------|----------------------------------------------------------------|
//! | [`fold`]  | Works out constant expressions and branches at compile time    |
//! | [`dce`]   | Removes assignments nothing uses, and the locals they assigned |
//! | [`shake`] | Removes the functions and structs nothing reachable uses       |

pub mod dce;
pub mod fold;
pub mod shake;

pub use dce::dce;
pub use fold::fold;
pub use shake::shake;

use som_mir::{FuncId, Mir};

/// A copy of a base ([`Mir::after`]) that programs reach through `roots`, optimized for its C,
/// and which of its functions are to be compiled noted in both: those the roots run. The base
/// itself stays as it was lowered, which is what compile-time code runs and shaders are made of.
pub fn optimized_base(mir: &mut Mir, roots: &[FuncId]) -> Mir {
    mir.compiled = std::sync::Arc::new(shake::reached(mir, roots.to_vec()));
    // The functions are most of it.
    let funcs = std::mem::take(&mut mir.funcs);
    let mut optimized = mir.clone();
    optimized.funcs = funcs.clone_at_once();
    mir.funcs = funcs;
    fold(&mut optimized);
    dce(&mut optimized);
    optimized
}

/// Runs every pass over `mir`, in order.
pub fn optimize(mir: &mut Mir) {
    // What nothing calls isn't worth folding: most of the standard library, in most
    // programs.
    shake(mir);
    // Folding first: a branch folded away can leave functions nothing calls any more.
    fold(mir);
    // Then what folding left unread, and what only that read. Before shaking: a struct
    // only dead locals had is unused now.
    dce(mir);
    shake(mir);
}
