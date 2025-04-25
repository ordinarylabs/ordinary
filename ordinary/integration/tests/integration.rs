use bytes::Bytes;
use gobetween::{Integration, IntegrationConfig, Kind};

#[tokio::test]
async fn all() -> Result<(), Box<dyn std::error::Error>> {
    let integration = Integration::new(IntegrationConfig {
        name: "test".into(),
        kind: Kind::Rest {
            method: "GET".into(),
            headers: vec![],
        },
        endpoint: "https://jsonplaceholder.typicode.com/todos/1".into(),
        send: vec![],
        recv: vec![],
    })?;

    let result = integration.json(&Bytes::new()).await?;

    Ok(())
}
