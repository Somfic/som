use som_base::diagnostics::{closest_match, edit_distance, pascal_case, snake_case};

#[test]
fn edit_distance_counts_characters() {
    assert_eq!(edit_distance("kitten", "sitting"), 3);
    assert_eq!(edit_distance("", "abc"), 3);
    assert_eq!(edit_distance("same", "same"), 0);
    // `é` is two bytes but one character.
    assert_eq!(edit_distance("café", "cafe"), 1);
    // Swapping two neighbouring characters is one edit.
    assert_eq!(edit_distance("deom", "demo"), 1);
    assert_eq!(edit_distance("ab", "ba"), 1);
}

#[test]
fn closest_match_respects_the_limit() {
    let names = vec!["count".to_string(), "total".to_string()];
    assert_eq!(closest_match("cuont", &names, 2), Some("count"));
    assert_eq!(closest_match("zzzzz", &names, 2), None);
}

#[test]
fn snake_case_names() {
    for (c, som) in [
        ("InitWindow", "init_window"),
        ("GetFPS", "get_fps"),
        ("Vector2Add", "vector2_add"),
        ("DrawText3D", "draw_text3d"),
        ("LoadHTTPData", "load_http_data"),
        ("demo_add", "demo_add"),
        ("printf", "printf"),
        ("SDL_CreateWindow", "sdl_create_window"),
    ] {
        assert_eq!(snake_case(c), som, "{c}");
    }
}

#[test]
fn pascal_case_names() {
    for (c, som) in [
        ("ma_resampler_config", "MaResamplerConfig"),
        ("Color", "Color"),
        ("Vector2", "Vector2"),
        ("SDL_Rect", "SDLRect"),
        ("_private_tag", "PrivateTag"),
        ("point", "Point"),
    ] {
        assert_eq!(pascal_case(c), som, "{c}");
    }
}

