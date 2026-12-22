//! What `@variant` goes by: a uniform that picks which version of the shader is run.
//!
//! Each is an `override`, a constant WebGPU takes when it makes the pipeline, so the GPU's own
//! compiler leaves out what it rules out. The host is told which words of the uniform buffer
//! they're for by a line of the WGSL ([`VARIANTS`]). Made with none of them, as past the most
//! versions the host makes, a shader reads the uniforms themselves: every way's code is in it.

use som_base::message::code;
use som_base::msg;
use som_mir::Operand;

use crate::Translator;
use crate::body::Body;
use crate::error::Problem;
use crate::types::Scalar;

/// What the line that says which words pick the version starts with.
const VARIANTS: &str = "// variants:";
/// The `override` that has the shader read the uniforms themselves: 1 unless the host says 0.
const GENERAL: &str = "som_general";

/// `som::gpu::variant`, as a function's name starts.
pub(crate) const VARIANT: &str = "som::gpu::variant<";

/// A uniform that picks the version: its member of the uniforms, how it's read there, and what
/// it is.
pub(crate) struct Variant {
    member: String,
    value: String,
    scalar: Scalar,
}

impl Body<'_> {
    /// The call that gives the uniform `operand` is, as the version run has it.
    pub(crate) fn variant(&mut self, t: &mut Translator, operand: &Operand) -> Result<String, Problem> {
        let path = match operand {
            Operand::Copy(place) | Operand::Move(place) => self.uniform_read(t, place),
            Operand::Const(_) => None,
        };
        let picked = path.and_then(|path| {
            let node = t.uniform_nodes[&path].clone();
            let scalar = t.scalar(node.ty).ok().flatten()?;
            let member = node.value.split_once("som_u.")?.1;
            let end = member.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(member.len());
            let member = member[..end].to_string();
            (scalar != Scalar::Float).then_some(Variant { member, value: node.value, scalar })
        });
        let Some(picked) = picked else {
            return Err(Problem {
                message: msg![code("@variant"), " goes by a uniform"],
                span: self.span.clone(),
                label: "this isn't one, a whole number or a `bool`".into(),
                hint: Some(msg![
                    "the version of the shader is picked before it runs, for all it draws: what \
                     differs from pixel to pixel can't pick it. A plain ",
                    code("if"),
                    " can go by anything"
                ]),
            });
        };
        let at = (t.variants.iter().position(|v| v.member == picked.member)).unwrap_or_else(|| {
            t.variants.push(picked);
            t.variants.len() - 1
        });
        Ok(format!("som_variant_{at}()"))
    }
}

impl Translator<'_> {
    /// The `override`s and what reads each.
    pub(crate) fn wgsl_variants(&self) -> String {
        if self.variants.is_empty() {
            return String::new();
        }
        let mut out = format!("@id(0) override {GENERAL}: u32 = 1u;\n");
        for (i, v) in self.variants.iter().enumerate() {
            let given = match v.scalar {
                Scalar::Bool => format!("som_version_{i} != 0u"),
                Scalar::Int => format!("bitcast<i32>(som_version_{i})"),
                _ => format!("som_version_{i}"),
            };
            out.push_str(&format!(
                "@id({}) override som_version_{i}: u32 = 0u;\n\
                 fn som_variant_{i}() -> {} {{\n    if ({GENERAL} != 0u) {{ return {}; }}\n    return {given};\n}}\n",
                i + 1,
                v.scalar.name(),
                v.value,
            ));
        }
        out
    }

    /// The line that tells the host which word of the uniform buffer each is for, in order:
    /// where `module`, the WGSL read, has them.
    pub(crate) fn variants_line(&self, module: &naga::Module) -> String {
        if self.variants.is_empty() {
            return String::new();
        }
        let uniforms = module.types.iter().find_map(|(_, ty)| match &ty.inner {
            naga::TypeInner::Struct { members, .. } if ty.name.as_deref() == Some("SomUniforms") => Some(members),
            _ => None,
        });
        let mut line = VARIANTS.to_string();
        for v in &self.variants {
            let member = (uniforms.into_iter().flatten())
                .find(|m| m.name.as_deref() == Some(&v.member))
                .expect("each is a member of the uniforms");
            line.push_str(&format!(" {}", member.offset / 4));
        }
        line.push('\n');
        line
    }
}
