use gobetween::{Integration, IntegrationConfig, IntegrationKind, PropertyKind};

#[tokio::test]
async fn all() -> Result<(), Box<dyn std::error::Error>> {
    let integration = Integration::new(IntegrationConfig {
        idx: 0,
        name: "test".into(),
        kind: IntegrationKind::Rest {
            method: "GET".into(),
            headers: vec![],
        },
        endpoint: "https://jsonplaceholder.typicode.com/todos/1".into(),
        send: PropertyKind::List {
            kind: Box::new(PropertyKind::String),
        },
        recv: PropertyKind::Object { props: vec![] },
    })?;

    let result = integration.json(String::new()).await?;

    Ok(())
}
