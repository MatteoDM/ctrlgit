//! `main` removes the variables that move the repository (`GIT_DIR`, `GIT_WORK_TREE`, ...)
//! before anything starts a thread or git: `ctrlgit_core::launch_env`'s own test checks what the
//! removal does (`tests/repository_environment.rs`); this one that `main` does it, after the modes
//! git starts the executable in (askpass, credential helper, diff tool launcher) and before the
//! window. The window can't be started in a test, so the order is read from `main`'s source.

#[test]
fn main_forgets_the_repository_of_the_environment_before_anything_starts() {
    let main = include_str!("../src/main.rs");
    let at = |needle: &str| {
        main.find(needle)
            .unwrap_or_else(|| panic!("main.rs no longer has `{needle}`"))
    };
    let forget = at("ctrlgit_core::launch_env::forget_the_repository_of_the_environment();");
    for before in [
        "difftool::run_as_tool_launcher()",
        "askpass::run_as_credential_helper()",
        "askpass::run_as_askpass()",
    ] {
        assert!(at(before) < forget, "`{before}` runs before the removal");
    }
    for after in [
        "std::panic::set_hook",
        "env_logger::init()",
        "eframe::run_native",
    ] {
        assert!(forget < at(after), "the removal comes before `{after}`");
    }
    // Once, in `main` itself, not commented out.
    assert_eq!(
        main.matches("forget_the_repository_of_the_environment()")
            .count(),
        1
    );
    let line_start = main[..forget].rfind('\n').map_or(0, |at| at + 1);
    assert!(!main[line_start..forget].trim_start().starts_with("//"));
}
