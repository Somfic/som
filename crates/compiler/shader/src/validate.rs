//! Each shader's WGSL, read and checked by naga, wgpu's own shader compiler, while compiling:
//! WGSL that wgpu would refuse when the program runs is a bug here, said before it runs.

/// What naga finds wrong with `wgsl`, if anything.
pub(crate) struct Invalid {
    /// naga's words.
    pub words: String,
    /// The line of `wgsl` it's on, numbered from 1, and its text.
    pub line: Option<(usize, String)>,
}

/// `wgsl` read by naga.
pub(crate) fn parse(wgsl: &str) -> Result<naga::Module, Invalid> {
    naga::front::wgsl::parse_str(wgsl).map_err(|e| invalid(e.message().to_string(), e.location(wgsl), wgsl))
}

/// What naga finds wrong with `module`, which is `wgsl` read.
pub(crate) fn validate(module: &naga::Module, wgsl: &str) -> Result<(), Invalid> {
    let flags = naga::valid::ValidationFlags::all();
    // Ray queries are only used where a shader traces an `Accelerated` scene, which the host
    // only loads on a GPU that has them.
    // So is the list of textures, which any pixel can pick its own from.
    let capabilities = naga::valid::Capabilities::default()
        | naga::valid::Capabilities::RAY_QUERY
        | naga::valid::Capabilities::TEXTURE_AND_SAMPLER_BINDING_ARRAY
        | naga::valid::Capabilities::TEXTURE_AND_SAMPLER_BINDING_ARRAY_NON_UNIFORM_INDEXING;
    let mut validator = naga::valid::Validator::new(flags, capabilities);
    validator.validate(module).map_err(|e| {
        // The error and each cause under it: "Function [3] 'f' is invalid", "Expression [7] …".
        let mut words = e.to_string();
        let mut cause = std::error::Error::source(e.as_inner());
        while let Some(c) = cause {
            words.push_str(": ");
            words.push_str(&c.to_string());
            cause = c.source();
        }
        invalid(words, e.location(wgsl), wgsl)
    })?;
    Ok(())
}

fn invalid(words: String, at: Option<naga::SourceLocation>, wgsl: &str) -> Invalid {
    let line = at.and_then(|at| {
        let n = at.line_number as usize;
        wgsl.lines()
            .nth(n.checked_sub(1)?)
            .map(|text| (n, text.trim().to_string()))
    });
    Invalid { words, line }
}

/// The constants declared at the top of `wgsl` that Metal can't have there, by name.
///
/// naga gives Metal a `packed_float3` for a `vec3` with the next member right after it, and a
/// padding member for each gap a `float3`'s 16 bytes don't fill. A constant at the top is a
/// brace list, with `{}` for each padding member and `float3(…)` for a packed `vec3`; past a
/// padding member, Metal won't make a `packed_float3` from a `float3` there, and says the
/// program has "global constructors". Made where the shader starts, as a `var<private>`,
/// it's fine.
pub(crate) fn metal_breaks(module: &naga::Module) -> Vec<String> {
    (module.constants.iter())
        .filter(|(_, c)| breaks_metal(module, c.ty))
        .filter_map(|(_, c)| c.name.clone())
        .collect()
}

/// Whether type `ty` has a packed `vec3` after a padding member, in it or anything inside it.
fn breaks_metal(module: &naga::Module, ty: naga::Handle<naga::Type>) -> bool {
    match module.types[ty].inner {
        naga::TypeInner::Array { base, .. } => breaks_metal(module, base),
        naga::TypeInner::Struct { ref members, span } => {
            let mut padded = false;
            let mut end = 0;
            for (i, member) in members.iter().enumerate() {
                padded |= member.offset > end;
                let size = module.types[member.ty].inner.size(module.to_ctx());
                let next = members.get(i + 1).map_or(span, |m| m.offset);
                let vec3 = matches!(
                    module.types[member.ty].inner,
                    naga::TypeInner::Vector {
                        size: naga::VectorSize::Tri,
                        ..
                    }
                );
                let packed = vec3 && next == member.offset + size;
                if (padded && packed) || breaks_metal(module, member.ty) {
                    return true;
                }
                // Not packed, a `vec3` is a `float3`: 16 bytes.
                end = member.offset + if vec3 && !packed { 16 } else { size };
            }
            false
        }
        _ => false,
    }
}
