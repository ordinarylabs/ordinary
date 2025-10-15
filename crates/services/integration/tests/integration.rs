use configinator::{IntegrationConfig, IntegrationProtocol};
use gobetween::Integration;
use notatype::Kind;

#[test]
fn all() -> Result<(), Box<dyn std::error::Error>> {
    let integration = Integration::new(IntegrationConfig {
        idx: 0,
        name: "test".into(),
        protocol: IntegrationProtocol::Rest {
            method: "GET".into(),
            headers: vec![],
        },
        endpoint: "https://jsonplaceholder.typicode.com/todos/1".into(),
        send: Kind::List {
            kind: Box::new(Kind::String),
        },
        recv: Kind::Object {
            name: "test".into(),
            fields: vec![],
        },
        secrets: None,
    })?;

    let mut send_builder = flexbuffers::Builder::new(flexbuffers::BuilderOptions::SHARE_NONE);
    let mut send_builder_vec = send_builder.start_vector();

    send_builder_vec.push("one");
    send_builder_vec.push("two");
    send_builder_vec.push("three");

    send_builder_vec.end_vector();

    integration.call(send_builder.view())?;

    Ok(())
}
