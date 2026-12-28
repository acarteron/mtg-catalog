//! Writes crates/proto/src/gen from /proto. Needs protoc. Run by proto/generate.sh.

fn main() -> std::io::Result<()> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../proto");
    prost_build::Config::new()
        // Maps in a fixed order: the same state always gives the same bytes.
        .btree_map(["."])
        // Kept as is in the state of a game.
        .type_attribute(
            "mtg.game.v1.Card",
            "#[derive(serde::Serialize, serde::Deserialize)] #[serde(default)]",
        )
        .out_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../proto/src/gen"))
        .compile_protos(
            &[
                format!("{root}/mtg/game/v1/game.proto"),
                format!("{root}/mtg/engine/v1/engine.proto"),
            ],
            &[root],
        )
}
