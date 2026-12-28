//! Messages exchanged with the clients (`game`) and with the Go server (`engine`).

mod mtg {
    pub mod game {
        #[allow(clippy::all)]
        #[rustfmt::skip]
        pub mod v1 {
            include!("gen/mtg.game.v1.rs");
        }
    }
    pub mod engine {
        #[allow(clippy::all)]
        #[rustfmt::skip]
        pub mod v1 {
            include!("gen/mtg.engine.v1.rs");
        }
    }
}
pub use mtg::{engine::v1 as engine, game::v1 as game};
pub use prost::Message;
