use configinator::{IntegrationConfig, IntegrationProtocol};
use gobetween::Integration;
use notatype::Kind;

#[tokio::test]
async fn all() -> Result<(), Box<dyn std::error::Error>> {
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
    })?;

    let result = integration.json(String::new()).await?;

    Ok(())
}
