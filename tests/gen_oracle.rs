//! Regenerates the committed prost decoder. Invoked by scripts/gen_oracle.sh.

#[test]
#[ignore = "run scripts/gen_oracle.sh"]
fn regenerate_oracle() {
    let out = std::path::Path::new("tests/oracle");
    std::fs::create_dir_all(out).expect("create tests/oracle");
    let mut config = prost_build::Config::new();
    config.out_dir(out);
    config
        .compile_protos(&["tests/vector_tile.proto"], &["tests"])
        .expect("compile vector_tile.proto");
}
