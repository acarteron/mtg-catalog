//! The engine behind a local socket. Each request carries the state, so any process can answer it and
//! a restart loses nothing.

use mtg_proto::Message;
use mtg_proto::engine::{Apply, Request, Response, Setup, request::Kind};
use mtg_proto::game::{Error, ErrorCode};
use mtg_table::{Refused, Table};
use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::ExitCode;
use std::{env, fs};

const MAX_FRAME: u32 = 16 << 20;

/// Answers each connection in its own thread, forever.
pub fn serve(listener: &UnixListener) -> io::Result<()> {
    serve_with(listener, answer)
}

/// The same for another program with the same frames.
pub fn serve_with<M: Message + 'static>(
    listener: &UnixListener,
    answer: fn(&[u8]) -> M,
) -> io::Result<()> {
    for stream in listener.incoming() {
        let stream = stream?;
        std::thread::spawn(move || {
            if let Err(e) = answer_all(stream, answer) {
                eprintln!("connection: {e}");
            }
        });
    }
    Ok(())
}

fn answer_all<M: Message>(mut s: UnixStream, answer: fn(&[u8]) -> M) -> io::Result<()> {
    while let Some(request) = read_frame(&mut s)? {
        write_frame(&mut s, &answer(&request))?;
    }
    Ok(())
}

/// None when the other side has closed the connection.
pub fn read_frame(s: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut len = [0; 4];
    match s.read_exact(&mut len) {
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        r => r?,
    }
    let len = u32::from_be_bytes(len);
    if len > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("a frame of {len} bytes"),
        ));
    }
    let mut bytes = vec![0; len as usize];
    s.read_exact(&mut bytes)?;
    Ok(Some(bytes))
}

pub fn write_frame(s: &mut impl Write, message: &impl Message) -> io::Result<()> {
    let bytes = message.encode_to_vec();
    s.write_all(&[&(bytes.len() as u32).to_be_bytes(), &bytes[..]].concat())
}

fn answer(request: &[u8]) -> Response {
    // A bug met by one game must not stop the others.
    let result = std::panic::catch_unwind(|| match Request::decode(request).map(|r| r.kind) {
        Ok(Some(Kind::Setup(s))) => setup(&s),
        Ok(Some(Kind::Apply(a))) => apply(&a),
        Ok(Some(Kind::Views(v))) => Ok(views(&read(&v.state)?)),
        _ => refuse(ErrorCode::Malformed, "not a request"),
    });
    let refused = match result {
        Ok(Ok(response)) => return response,
        Ok(Err(refused)) => refused,
        Err(_) => Refused {
            code: ErrorCode::Unavailable,
            message: "the engine failed".into(),
        },
    };
    let error = Error {
        code: refused.code as i32,
        message: refused.message,
        ..Default::default()
    };
    Response {
        error: Some(error),
        ..Default::default()
    }
}

fn refuse<T>(code: ErrorCode, message: &str) -> Result<T, Refused> {
    Err(Refused {
        code,
        message: message.into(),
    })
}

fn read(state: &[u8]) -> Result<Table, Refused> {
    Table::read(state)
        .or_else(|e| refuse(ErrorCode::Unavailable, &format!("unreadable state: {e}")))
}

fn views(t: &Table) -> Response {
    Response {
        seq: t.seq(),
        views: t.seats().map(|s| t.view(s)).collect(),
        finished: t.finished(),
        winner: t.winner(),
        ..Default::default()
    }
}

fn setup(s: &Setup) -> Result<Response, Refused> {
    let t = Table::new(s)?;
    Ok(Response {
        state: t.write(),
        ..views(&t)
    })
}

fn apply(a: &Apply) -> Result<Response, Refused> {
    let Some(action) = a.command.as_ref().and_then(|c| c.action.as_ref()) else {
        return refuse(ErrorCode::Malformed, "a command without action");
    };
    let before = read(&a.state)?;
    let (after, happened) = before.act(a.seat, action, &a.seed)?;
    let events = after
        .seats()
        .map(|reader| mtg_proto::game::Event {
            actor: a.seat,
            ..Table::event(&before, &after, &happened, reader)
        })
        .collect();
    Ok(Response {
        state: after.write(),
        seq: after.seq(),
        events,
        views: after
            .seats()
            .filter(|&s| s == a.view)
            .map(|s| after.view(s))
            .collect(),
        finished: after.finished(),
        winner: after.winner(),
        ..Default::default()
    })
}

/// A program that listens on the socket named by a variable, or with `ping`, tells if one does.
pub fn program(
    name: &str,
    variable: &str,
    default: &str,
    serve: fn(&UnixListener) -> io::Result<()>,
) -> ExitCode {
    let path = env::var(variable).unwrap_or_else(|_| default.into());
    let result = match env::args().nth(1).as_deref() {
        None => listen(&path).and_then(|listener| {
            eprintln!("{name} listening on {path}");
            serve(&listener)
        }),
        Some("ping") => UnixStream::connect(&path).map(|_| ()),
        Some(_) => Err(io::Error::other(format!("usage: {name} [ping]"))),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{name}: {path}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn listen(path: &str) -> io::Result<UnixListener> {
    // Left by a process that was killed. A socket still in use is not taken over.
    if UnixStream::connect(path).is_ok() {
        return Err(io::Error::other("another one listens there"));
    }
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    UnixListener::bind(path)
}
