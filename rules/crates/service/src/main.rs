//! `engine`: listens on the socket named by ENGINE_SOCKET.
//! `engine ping`: succeeds if something listens there.

use std::process::ExitCode;

fn main() -> ExitCode {
    mtg_service::program(
        "engine",
        "ENGINE_SOCKET",
        "/run/engine/engine.sock",
        mtg_service::serve,
    )
}
