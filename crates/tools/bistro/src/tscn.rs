//! Godot's text formats, `.tscn` scenes and `.tres` resources: a list of `[sections]`, each with
//! the `key = value` lines below it. Values are kept as the text they are written in.

use std::collections::HashMap;

use crate::math::{self, M4};

/// One `[kind attr=value …]` header and the properties under it.
pub struct Section {
    pub kind: String,
    pub attrs: HashMap<String, String>,
    pub props: Vec<(String, String)>,
}

impl Section {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }

    pub fn prop(&self, key: &str) -> Option<&str> {
        self.props.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// The kinds of section a header can be: a line in a multi-line value that happens to look like
/// `[…]` isn't one.
const KINDS: [&str; 7] = ["gd_scene", "gd_resource", "ext_resource", "sub_resource", "node", "resource", "connection"];

pub fn parse(text: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.starts_with('[') && line.ends_with(']') && KINDS.iter().any(|k| line[1..].starts_with(k)) {
            sections.push(header(&line[1..line.len() - 1]));
        } else if let (Some(section), Some((key, value))) = (sections.last_mut(), line.split_once(" = ")) {
            if !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '/') {
                section.props.push((key.to_string(), value.to_string()));
            }
        }
    }
    sections
}

/// `node name="A" parent="." instance=ExtResource("1_x")`: the kind, then each attribute. A
/// quoted value is kept without its quotes, a call like `ExtResource("1_x")` whole.
fn header(body: &str) -> Section {
    let (kind, rest) = body.split_once(' ').unwrap_or((body, ""));
    let bytes = rest.as_bytes();
    let mut attrs = HashMap::new();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i] == b' ' {
            i += 1;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' {
            i += 1;
        }
        let key = rest[key_start..i].trim().to_string();
        i += 1;
        if i >= bytes.len() {
            break;
        }
        let value = if bytes[i] == b'"' {
            let start = i + 1;
            i = start;
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            let value = rest[start..i.min(bytes.len())].to_string();
            i += 1;
            value
        } else {
            let start = i;
            let (mut depth, mut quoted) = (0, false);
            while i < bytes.len() && (depth > 0 || quoted || bytes[i] != b' ') {
                match bytes[i] {
                    b'"' => quoted = !quoted,
                    b'(' if !quoted => depth += 1,
                    b')' if !quoted => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
            rest[start..i].to_string()
        };
        attrs.insert(key, value);
    }
    Section { kind: kind.to_string(), attrs, props: Vec::new() }
}

/// The id in `ExtResource("1_x")` or `SubResource("1_x")`, and which of the two it is.
pub fn reference(value: &str) -> Option<(&str, &str)> {
    let open = value.find("(\"")?;
    let close = value.rfind("\")")?;
    (close > open + 1).then(|| (&value[..open], &value[open + 2..close]))
}

/// The numbers in `Name(1, 2, 3)`.
pub fn numbers(value: &str) -> Vec<f64> {
    let inner = value.split_once('(').map(|(_, rest)| rest.trim_end_matches(')')).unwrap_or(value);
    inner.split(',').filter_map(|n| n.trim().parse().ok()).collect()
}

/// A `Transform3D(xx, xy, xz, yx, yy, yz, zx, zy, zz, ox, oy, oz)`: the rows of the basis, then the origin.
pub fn transform(value: &str) -> Option<M4> {
    let n = numbers(value);
    (n.len() == 12).then(|| math::from_rows(&n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_header_has_its_attributes_and_the_properties_below() {
        let text = "[gd_scene load_steps=2 format=3]\n\n[node name=\"A B\" type=\"Node3D\" parent=\"Level Geometry/X\" node_paths=PackedStringArray(\"a\", \"b\") instance=ExtResource(\"1_x\")]\ntransform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 4, 5, 6)\nvisible = false\n";
        let sections = parse(text);
        let node = &sections[1];
        assert_eq!(node.attr("name"), Some("A B"));
        assert_eq!(node.attr("parent"), Some("Level Geometry/X"));
        assert_eq!(node.attr("instance").and_then(reference), Some(("ExtResource", "1_x")));
        assert_eq!(node.prop("visible"), Some("false"));
    }

    #[test]
    fn a_transform_is_the_basis_by_rows_then_the_origin() {
        // A quarter turn about y: x goes to -z, so the first column is (0, 0, -1).
        let m = transform("Transform3D(0, 0, 1, 0, 1, 0, -1, 0, 0, 4, 5, 6)").unwrap();
        assert_eq!([m[0][2], m[2][0]], [1.0, -1.0]);
        assert_eq!([m[0][3], m[1][3], m[2][3]], [4.0, 5.0, 6.0]);
    }
}
