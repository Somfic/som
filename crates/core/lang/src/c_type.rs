//! `@c_type("void *(void *, const void *, unsigned long)")`: an extern function's type as C
//! declares it, so the prototype written for it is the C library's own.

/// A C function type, split: what it returns, and each parameter's type.
#[derive(Debug, PartialEq, Eq)]
pub struct CFunctionType<'a> {
    pub returns: &'a str,
    pub params: Vec<&'a str>,
    pub variadic: bool,
}

/// `int (const char *, ...)` split into `int`, `[const char *]` and variadic. `None` for
/// what isn't a function type, or returns a function pointer.
pub fn c_function_type(text: &str) -> Option<CFunctionType<'_>> {
    let text = text.trim();
    let inner = text.strip_suffix(')')?;
    // The `(` matching the last `)`: a parameter can be a function pointer.
    let mut depth = 0;
    let mut open = None;
    for (i, c) in inner.char_indices().rev() {
        match c {
            ')' => depth += 1,
            '(' if depth == 0 => {
                open = Some(i);
                break;
            }
            '(' => depth -= 1,
            _ => {}
        }
    }
    let open = open?;
    let returns = inner[..open].trim();
    if returns.is_empty() || returns.contains('(') {
        return None;
    }
    let mut params = split_top_level(&inner[open + 1..]);
    let variadic = params.last() == Some(&"...");
    if variadic {
        params.pop();
    }
    if params == ["void"] {
        params.clear();
    }
    if params.iter().any(|p| p.is_empty()) {
        return None;
    }
    Some(CFunctionType {
        returns,
        params,
        variadic,
    })
}

/// `a, void (*)(int, int), b` at its commas outside parentheses.
fn split_top_level(text: &str) -> Vec<&str> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(text[start..].trim());
    parts
}

/// The `struct` tags `ty` names, which C needs declared before a prototype uses them.
pub fn c_struct_tags(ty: &str) -> impl Iterator<Item = &str> {
    ty.split("struct ").skip(1).filter_map(|rest| {
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        (end > 0).then(|| &rest[..end])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits() {
        let memcpy = c_function_type("void *(void *, const void *, unsigned long)").unwrap();
        assert_eq!(memcpy.returns, "void *");
        assert_eq!(memcpy.params, ["void *", "const void *", "unsigned long"]);
        assert!(!memcpy.variadic);

        let printf = c_function_type("int (const char *, ...)").unwrap();
        assert_eq!(printf.params, ["const char *"]);
        assert!(printf.variadic);

        let qsort = c_function_type(
            "void (void *, unsigned long, unsigned long, int (*)(const void *, const void *))",
        )
        .unwrap();
        assert_eq!(qsort.params[3], "int (*)(const void *, const void *)");

        assert_eq!(c_function_type("int (void)").unwrap().params.len(), 0);
        assert!(c_function_type("void (*(int, void (*)(int)))(int)").is_none());
        assert!(c_function_type("int").is_none());
    }

    #[test]
    fn struct_tags() {
        let tags: Vec<_> = c_struct_tags("struct __sFILE *").collect();
        assert_eq!(tags, ["__sFILE"]);
    }
}
