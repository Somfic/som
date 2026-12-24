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

/// A copy of a base ([`Mir::after`]), optimized for its C. The base itself stays as it was lowered, which is what
/// compile-time code runs and shaders are made of. [`compile_base`] finishes it, once those are.
pub fn optimized_base(mir: &Mir) -> Mir {
    let mut optimized = mir.clone();
    // The functions are most of it.
    optimized.funcs = mir.funcs.clone_at_once();
    fold(&mut optimized);
    dce(&mut optimized);
    optimized
}

/// Notes in the base `mir`, and in `optimized`, made of it, which functions are to be compiled: those `roots`
/// run. The functions that give a shader's source, which `mir` has since it was made, are its too.
pub fn compile_base(mir: &mut Mir, optimized: &mut Mir, roots: &[FuncId]) {
    let own = mir.funcs.unit();
    for &instance in mir.wgsl.keys().filter(|id| id.unit() == own) {
        optimized.funcs[instance].body = mir.funcs[instance].body.clone();
    }
    optimized.hot = mir.hot.clone();
    mir.compiled = std::sync::Arc::new(shake::reached(mir, roots.to_vec()));
    optimized.compiled = mir.compiled.clone();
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
