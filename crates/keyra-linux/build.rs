fn main() {
    #[cfg(target_os = "linux")]
    {
        let lib = pkg_config::probe_library("atspi-2").expect("install libatspi2.0-dev");
        bindgen::Builder::default()
            .header_contents("keyra.h", "#include <atspi/atspi.h>")
            .clang_args(lib.include_paths.iter().map(|p| format!("-I{}", p.display())))
            .allowlist_function("atspi_(init|rect_get_type|set_timeout|get_desktop|state_set_contains)")
            .allowlist_function("atspi_accessible_(clear_cache|get_(child_count|child_at_index|parent|process_id|state_set|role|component_iface|text_iface|name|description|index_in_parent|selection_iface))")
            .allowlist_function("atspi_component_get_(accessible_at_point|extents)")
            .allowlist_function("atspi_text_(get_(character_count|offset_at_point|n_selections)|add_selection|set_selection)")
            .allowlist_function("atspi_selection_select_child")
            .opaque_type("(_AtspiAccessible|_AtspiStateSet|_GError|_AtspiComponent|_AtspiText)")
            .prepend_enum_name(false)
            .generate_comments(false)
            .layout_tests(false)
            .generate().expect("AT-SPI bindings")
            .write_to_file(std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("atspi.rs")).unwrap();
    }
}
