//! Publishing: every path dependency between the swath crates names a version, and that
//! version is the workspace's, so `cargo publish` resolves the crates.io copy that matches.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const CRATES: [&str; 4] = ["swath-core", "swath-jpeg", "swath-codecs", "swath"];

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/{path}")).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn workspace_version() -> String {
    let root = read("Cargo.toml");
    let section = root
        .split("[workspace.package]")
        .nth(1)
        .expect("[workspace.package]");
    let line = section
        .lines()
        .find(|l| l.starts_with("version"))
        .expect("workspace version");
    line.split('"').nth(1).expect("quoted version").to_string()
}

#[test]
fn path_dependencies_carry_the_workspace_version() {
    let version = workspace_version();
    let mut checked = 0;
    for krate in CRATES {
        let manifest = read(&format!("crates/{krate}/Cargo.toml"));
        assert!(
            manifest.contains("version.workspace = true"),
            "{krate} must take the workspace version"
        );
        for line in manifest.lines().filter(|l| l.contains("path = \"../swath")) {
            assert!(
                line.contains(&format!("version = \"{version}\"")),
                "{krate}: `{line}` needs version = \"{version}\""
            );
            checked += 1;
        }
    }
    assert_eq!(
        checked, 5,
        "swath-jpeg and swath-codecs use swath-core; swath uses all three"
    );
}
