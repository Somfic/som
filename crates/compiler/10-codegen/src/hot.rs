//! What a program built to have its shaders swapped while it runs (`som run --hot`, `Mir::hot`)
//! does with each shader's source: the function giving it notes it under the shader's name for
//! the runtime in `hot.c`, which `shader::current` asks for the one swapped in. In any other
//! program, `shader::current` is told there's none.

use crate::Emitter;
use crate::names::local_names;
use som_mir::{Body, ConstKind, FuncId, Function, Mir, Operand, Rvalue, StatementKind, Ty};

/// What names the folder the swapped sources are in, when the program is run.
pub const HOT_VAR: &str = "SOM_HOT";

/// The runtime's function a shader's source is noted with, and the name of what declares it
/// among the helpers.
const LOOKUP: &str = "som_hot_wgsl";

/// What the runtime keeps of each source, and how it's noted: in each C file that gives one,
/// and the runtime's.
const DECLARATIONS: &str = "#ifndef SOM_HOT_SLOT
#define SOM_HOT_SLOT
struct som_hot_slot { const char* name; uint64_t seen; void* text; };
void* som_hot_wgsl(struct som_hot_slot* slot, const char* name, void* text);
#endif
";

const RUNTIME: &str = include_str!("hot.c");

/// What `shader::current` asks in a program that isn't built to swap its shaders.
const NONE: &str = "void* som_hot_current(uint8_t* source) { (void)source; return 0; }\n";

/// What `shader::current` asks, once in the program: the runtime, if `mir` is built to swap its
/// shaders, or what says there's nothing swapped.
pub(crate) fn runtime(mir: &Mir) -> String {
    match mir.hot.is_empty() {
        true => NONE.to_string(),
        false => format!("{DECLARATIONS}{RUNTIME}"),
    }
}

impl<'a> Emitter<'a> {
    /// Function `id`, which gives a shader's source, as one that also notes it under `name` for the
    /// runtime. `false`, and nothing written, if `body` isn't a source given.
    pub(crate) fn hot_function(&mut self, id: FuncId, func: &Function, body: &'a Body, name: &str) -> bool {
        let Some(text) = given_text(body) else {
            return false;
        };
        if !matches!(self.mir.types.get(func.ret), Ty::Struct(..)) {
            return false;
        }
        let block = self.text_block(text.as_bytes());
        (self.helpers.borrow_mut())
            .entry(LOOKUP.to_string())
            .or_insert_with(|| DECLARATIONS.to_string());
        let locals = local_names(self.mir, body, &self.function_names);
        let signature = self.signature(id, func, Some(&locals));
        let ty = self.ty(func.ret);
        self.line(format!("// {}", func.name));
        self.line(format!("{signature} {{"));
        self.line("    static struct som_hot_slot som_slot;".to_string());
        self.line(format!(
            "    return ({ty}){{{LOOKUP}(&som_slot, {}, (void*)&{block})}};",
            crate::runtime::c_string(name.as_bytes())
        ));
        self.line("}");
        self.line("");
        true
    }
}

/// The text `body` gives, if all it does is give one.
fn given_text(body: &Body) -> Option<&str> {
    let block = body.blocks.iter().next()?;
    match &block.stmts[..] {
        [statement] => match &statement.kind {
            StatementKind::Assign(_, Rvalue::Use(Operand::Const(c))) => match &c.kind {
                ConstKind::Str(text) => Some(text),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}
