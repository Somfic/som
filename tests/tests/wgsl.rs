//! Every shader in `corpus/shaders` that compiles is WGSL that wgpu takes: read and checked
//! by naga, wgpu's shader compiler.

use std::path::Path;

#[test]
fn shaders_are_valid_wgsl() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus/shaders");
    let mut checked = 0;
    let mut failed = Vec::new();
    let mut paths: Vec<_> = (std::fs::read_dir(&corpus).unwrap())
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .filter(|path| {
            let source = std::fs::read_to_string(path).unwrap();
            source.starts_with("// expect: exit") || source.starts_with("// expect: ok")
        })
        .collect();
    paths.extend(std::env::var_os("SOM_WGSL_EXTRA").map(std::path::PathBuf::from));
    for path in paths {
        let program = som_driver::check(&path, &Default::default())
            .unwrap_or_else(|_| panic!("{} doesn't compile", path.display()));
        for shader in &program.shaders {
            let wgsl = &shader.wgsl;
            // Laid out as `if`s and loops: a jump table only for what can't be, like a
            // `break` out of two loops, which nothing in the corpus does.
            if wgsl.contains("switch (bb)") {
                failed.push(format!(
                    "{}: `{}` fell back to a jump table:\n{wgsl}",
                    path.display(),
                    shader.name
                ));
            }
            if let Err(problem) = check(wgsl) {
                failed.push(format!(
                    "{}: naga rejected `{}`:\n{problem}\n{wgsl}",
                    path.display(),
                    shader.name
                ));
            }
            checked += 1;
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
    assert!(checked > 0, "no shaders were checked");
    eprintln!("checked {checked} shaders");
}

fn check(wgsl: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(wgsl).map_err(|e| e.emit_to_string(wgsl))?;
    // A shader's copy for a GPU with ray queries uses them; the host loads it only on one. So with the list of textures.
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::default()
            | naga::valid::Capabilities::RAY_QUERY
            | naga::valid::Capabilities::TEXTURE_AND_SAMPLER_BINDING_ARRAY
            | naga::valid::Capabilities::TEXTURE_AND_SAMPLER_BINDING_ARRAY_NON_UNIFORM_INDEXING,
    )
    .validate(&module)
    .map_err(|e| e.emit_to_string(wgsl))?;
    Ok(())
}

/// A struct or array `@const` is declared once, by its name, and read where it's declared:
/// not made again, or copied into a variable, wherever it's used.
#[test]
fn constants_are_declared_once() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus/shaders/constants.som");
    let program = som_driver::check(&path, &Default::default()).expect("constants.som compiles");
    let wgsl = &program.shaders.first().expect("one shader").wgsl;
    assert_eq!(
        wgsl.matches("const BALLS: array<Ball, 2> = ").count(),
        1,
        "{wgsl}"
    );
    assert!(
        wgsl.contains("BALLS["),
        "indexed where it's declared:\n{wgsl}"
    );
    assert!(
        !wgsl.contains("= BALLS;"),
        "copied into a variable:\n{wgsl}"
    );
}

/// naga gives Metal a constant at the top as a brace list, and Metal can't make a packed
/// `vec3` past padding there. An enum is laid out with no padding, so it stays a `const`; a
/// struct with a gap before a packed `vec3` is a `var<private>` instead.
#[test]
fn constants_are_ones_metal_can_have() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus/shaders/constants_metal_can_have.som");
    let program = som_driver::check(&path, &Default::default()).expect("it compiles");
    let wgsl = &program.shaders.first().expect("one shader").wgsl;
    assert!(wgsl.contains("const FINISHES: "), "{wgsl}");
    assert!(wgsl.contains("var<private> GAPPED: "), "{wgsl}");
}

/// A kernel given the item as it is reads it from the buffer it writes, at its own index.
#[test]
fn an_updating_kernel_reads_its_own_item() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus/shaders/kernel_update.som");
    let program = som_driver::check(&path, &Default::default()).expect("it compiles");
    let wgsl = &program.shaders.first().expect("one kernel").wgsl;
    let main = &wgsl[wgsl.find("fn cs_main").expect("an entry point")..];
    assert!(main.contains("(i, som_load_som_out(i * 4u))"), "{main}");
}

/// A kernel over an image works out each position from the index and the width it's given
/// last; a captured image is read a row of its own width at a time.
#[test]
fn image_kernels_read_and_give_positions() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus/shaders/image_kernel.som");
    let program = som_driver::check(&path, &Default::default()).expect("it compiles");
    let [next, age] = &program.shaders[..] else {
        panic!("two kernels")
    };
    let main = &next.wgsl[next.wgsl.find("fn cs_main").expect("an entry point")..];
    assert!(
        main.contains("vec2<i32>(i32(i % som_u.som_width), i32(i / som_u.som_width))"),
        "{main}"
    );
    assert!(
        next.wgsl.contains("* som_u.board_width + min(u32(max("),
        "{}",
        next.wgsl
    );
    let members = &next.wgsl[next.wgsl.find("struct SomUniforms").unwrap()..];
    let members = &members[..members.find('}').unwrap()];
    assert!(
        members.trim_end().ends_with("som_width: u32,"),
        "the image's width last:\n{members}"
    );
    assert!(
        age.wgsl.contains("som_load_som_out(i * 1u)"),
        "{}",
        age.wgsl
    );
}
