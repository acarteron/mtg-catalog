//! Messages of `proto/golden`, that Go and C# read too.

use mtg_proto::game::{
    ClientMessage, ErrorCode, Mulligan, ServerMessage, Zone, client_message, command,
    server_message,
};
use prost::Message;

/// Reads a message and checks it is written back the same.
fn golden<M: Message + Default>(name: &str) -> M {
    let path = format!(
        "{}/../../../proto/golden/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    let data = std::fs::read(path).unwrap();
    let message = M::decode(&data[..]).unwrap();
    assert_eq!(message.encode_to_vec(), data, "{name}: written differently");
    message
}

#[test]
fn golden_messages() {
    let Some(client_message::Kind::Command(c)) = golden::<ClientMessage>("command").kind else {
        panic!("not a command")
    };
    let Some(command::Action::Move(m)) = c.action else {
        panic!("not a move")
    };
    assert_eq!((m.to(), m.tapped), (Zone::Battlefield, true));
    assert_eq!(m.ids, [12, 40000]);

    let Some(server_message::Kind::Snapshot(s)) = golden::<ServerMessage>("snapshot").kind else {
        panic!("not a snapshot")
    };
    let view = s.view.unwrap();
    assert_eq!(view.mulligan(), Mulligan::Paris);
    assert_eq!(
        (view.players[0].name.as_str(), view.players[0].life),
        ("Zoé", -3)
    );

    assert!(matches!(
        golden::<ServerMessage>("event").kind,
        Some(server_message::Kind::Event(e)) if e.seq == 8 && e.gone == [9]
    ));
    assert!(matches!(
        golden::<ServerMessage>("error").kind,
        Some(server_message::Kind::Error(e)) if e.code() == ErrorCode::NotYours
    ));
}
