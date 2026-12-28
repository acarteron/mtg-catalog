//! `engine`: listens on the socket named by ENGINE_SOCKET.
//! `engine ping`: succeeds if something listens there.

use std::os::unix::net::{UnixListener, UnixStream};
use std::{env, fs, io, process::ExitCode};

fn main() -> ExitCode {
    let path = env::var("ENGINE_SOCKET").unwrap_or_else(|_| "/run/engine/engine.sock".into());
    let result = match env::args().nth(1).as_deref() {
        None => listen(&path),
        Some("ping") => UnixStream::connect(&path).map(|_| ()),
        Some(_) => Err(io::Error::other("usage: engine [ping]")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("engine: {path}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn listen(path: &str) -> io::Result<()> {
    // Left by a process that was killed. A socket still in use is not taken over.
    if UnixStream::connect(path).is_ok() {
        return Err(io::Error::other("another engine listens there"));
    }
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = UnixListener::bind(path)?;
    eprintln!("engine listening on {path}");
    mtg_service::serve(&listener)
}
