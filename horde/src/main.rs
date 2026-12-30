//! `horde`: listens on the socket named by HORDE_SOCKET. `horde ping`: succeeds if one listens there.

use std::process::ExitCode;

fn main() -> ExitCode {
    // The content is in the program: better to know now that it is broken.
    if let Err(e) = mtg_horde::check() {
        eprintln!("horde: {e}");
        return ExitCode::FAILURE;
    }
    mtg_service::program(
        "horde",
        "HORDE_SOCKET",
        "/run/engine/horde.sock",
        |listener| mtg_service::serve_with(listener, mtg_horde::answer),
    )
}
