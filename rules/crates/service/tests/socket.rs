use mtg_proto::Message;
use mtg_proto::engine::*;
use mtg_proto::game::{Card, Command, Draw, ErrorCode, Mulligan, Zone, command::Action};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};

fn connect(name: &str) -> UnixStream {
    let path = std::env::temp_dir().join(format!("mtg-{name}-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    std::thread::spawn(move || mtg_service::serve(&listener));
    let stream = UnixStream::connect(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    stream
}
fn ask(s: &mut UnixStream, kind: request::Kind) -> Response {
    let bytes = Request { kind: Some(kind) }.encode_to_vec();
    s.write_all(&(bytes.len() as u32).to_be_bytes()).unwrap();
    s.write_all(&bytes).unwrap();
    read(s)
}
fn read(s: &mut UnixStream) -> Response {
    let mut len = [0; 4];
    s.read_exact(&mut len).unwrap();
    let mut bytes = vec![0; u32::from_be_bytes(len) as usize];
    s.read_exact(&mut bytes).unwrap();
    Response::decode(&bytes[..]).unwrap()
}
fn setup() -> Setup {
    let pile = Pile {
        card: Some(Card {
            name: "Forest".into(),
            ..Default::default()
        }),
        count: 60,
        zone: Zone::Library as i32,
    };
    let seat = |name: &str| Seat {
        automatic: false,
        name: name.into(),
        piles: vec![pile.clone()],
    };
    Setup {
        rules_profile: "current".into(),
        mulligan: Mulligan::London as i32,
        life: 20,
        seats: vec![seat("A"), seat("B")],
        seed: vec![1; 32],
    }
}
fn draw(state: &[u8], seat: u32) -> request::Kind {
    let command = Command {
        client_cmd_id: "c1".into(),
        action: Some(Action::Draw(Draw { count: 1 })),
    };
    request::Kind::Apply(Apply {
        view: 0,
        state: state.to_vec(),
        seat,
        command: Some(command),
        seed: vec![2; 32],
    })
}

#[test]
fn a_game_over_the_socket() {
    let mut s = connect("game");
    let new = ask(&mut s, request::Kind::Setup(setup()));
    assert_eq!((new.seq, new.views.len(), new.error), (0, 2, None));
    let done = ask(&mut s, draw(&new.state, 1));
    assert_eq!((done.seq, done.events.len(), done.finished), (1, 2, false));
    assert_eq!(
        (
            done.events[0].actor,
            done.events[0].objects.len(),
            done.events[1].objects.len()
        ),
        (1, 1, 0)
    );
    let seen = ask(
        &mut s,
        request::Kind::Views(Views {
            state: done.state.clone(),
        }),
    );
    assert_eq!((seen.seq, seen.views.len(), seen.state.len()), (1, 2, 0));
    // Same question, same answer.
    assert_eq!(ask(&mut s, draw(&new.state, 1)), done);
}

#[test]
fn refusals_and_broken_requests_are_answers() {
    let mut s = connect("errors");
    let state = ask(&mut s, request::Kind::Setup(setup())).state;
    let code = |r: Response| {
        assert!(r.state.is_empty() && r.events.is_empty());
        r.error.unwrap().code()
    };
    assert_eq!(code(ask(&mut s, draw(&state, 9))), ErrorCode::Illegal);
    assert_eq!(
        code(ask(&mut s, draw(b"nonsense", 1))),
        ErrorCode::Unavailable
    );
    let empty = Apply {
        view: 0,
        state: state.clone(),
        seat: 1,
        command: Some(Command::default()),
        seed: vec![2; 32],
    };
    assert_eq!(
        code(ask(&mut s, request::Kind::Apply(empty))),
        ErrorCode::Malformed
    );
    s.write_all(&[0, 0, 0, 2, 0xff, 0xff]).unwrap();
    assert_eq!(code(read(&mut s)), ErrorCode::Malformed);
    // It goes on answering.
    assert_eq!(ask(&mut s, draw(&state, 1)).error, None);
    // A frame that announces too much ends the connection.
    s.write_all(&u32::MAX.to_be_bytes()).unwrap();
    assert_eq!(s.read(&mut [0; 4]).unwrap(), 0);
}
