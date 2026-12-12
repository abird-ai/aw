//! One-shot ABI 3 discovery. No registry, callback or invocation scope.

use super::{compile_schema, Error, Io, Options, Result, Spec, HANDSHAKE_TIMEOUT, MAX_FRAME};
use aw_control::process_extension::{
    self as wire, Answer, Call, HostCall, Manifest, Reply, Request, Token,
};
use tokio::time::{timeout_at, Instant};

pub const DEFINITION_ABI: u32 = wire::ABI as u32;

/// Inspect every explicitly selected ABI 3 child. Returns only checked offers;
/// discovery never installs a definition or authorizes a requested port.
pub async fn inspect_definitions(options: &Options) -> Result<Vec<Manifest>> {
    let specs = definition_specs(options)?;
    let mut offers = Vec::with_capacity(specs.len());
    for spec in specs {
        let (_, manifest) = describe(&spec, |_, _| ()).await?;
        offers.push(manifest);
    }
    Ok(offers)
}

pub(super) fn definition_specs(options: &Options) -> Result<Vec<Spec>> {
    let (specs, tools, hooks) = options.parsed_for(DEFINITION_ABI)?;
    if !tools.is_empty() || !hooks.is_empty() {
        return Err(Error::Denied(
            "extension discovery cannot grant tools or hooks",
        ));
    }
    Ok(specs)
}

pub(super) fn frame<T: serde::Serialize>(value: &T) -> Result<Vec<u8>> {
    let mut bytes = aw_agent_core::limits::bounded_json(value, MAX_FRAME - 1)
        .map_err(|_| Error::Limit("cannot encode bounded extension frame"))?;
    bytes.push(b'\n');
    Ok(bytes)
}

pub(super) async fn describe(
    spec: &Spec,
    mut checked: impl FnMut(jsonschema::Validator, jsonschema::Validator),
) -> Result<(Io, Manifest)> {
    let request = Request {
        v: wire::ABI,
        id: Token::new("h:1").expect("constant host request ID"),
        call: Call::Host(HostCall::Describe {
            extension: Token::new(spec.id.as_str())
                .map_err(|_| Error::Denied("invalid selected extension ID"))?,
        }),
    };
    let bytes = frame(&request)?;
    let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
    let mut io = Io::spawn(spec, deadline).await?;
    let frame = timeout_at(deadline, io.exchange(&bytes, deadline))
        .await
        .map_err(|_| Error::Timeout)??;
    let Answer::Manifest(manifest) = Reply::decode_for(&request, &frame)
        .map_err(|_| Error::Protocol("invalid ABI 3 describe reply"))?
    else {
        return Err(Error::Denied(
            "extension describe did not return a manifest",
        ));
    };
    if spec
        .required_revision
        .as_ref()
        .is_some_and(|r| r != manifest.revision.as_str())
    {
        return Err(Error::Denied(
            "extension manifest does not match selected ID/revision",
        ));
    }
    for declaration in &manifest.definitions {
        checked(
            compile_schema(declaration.input_schema.get())?,
            compile_schema(declaration.result_schema.get())?,
        );
    }
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    Ok((io, manifest))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    #[tokio::test]
    async fn explicit_describe_checks_the_whole_offer_without_enabling_callbacks() {
        // The child only answers the selected ABI, first host ID and extension.
        let program = r#"IFS= read -r req && test "$req" = '{"v":3,"id":"h:1","method":"describe","params":{"extension":"review"}}' && printf '%s\n' "$1""#;
        let options = |frame: &Value| Options {
            abi: Some(DEFINITION_ABI),
            processes: vec!["review=/bin/sh".into()],
            pins: vec!["review=demo.1".into()],
            child_args: vec![
                "review=-c".into(),
                format!("review={program}"),
                "review=sh".into(),
                format!("review={frame}"),
            ],
            ..Default::default()
        };
        // Discovery accepts wire labels, including IDs that cannot be native member names.
        let def = json!({"owner":"review","role":"view","id":"brief.v1","revision":"v1","contract_version":1});
        let mut frame = json!({"v":3,"id":"h:1","ok":true,"result":{"name":"review","revision":"demo.1","definitions":[{"definition":def,"input_schema":{},"result_schema":{"type":"string"},"requested_ports":["state_read"]}]}});
        let selected = options(&frame);
        let offers = inspect_definitions(&selected).await.unwrap();
        assert_eq!(offers[0].definitions[0].definition.id.as_str(), "brief.v1");
        assert!(
            selected.parsed().is_err(),
            "not eligible for ABI 2 attachment"
        );
        let mut with_grant = selected;
        with_grant.extension_tool_allow.push("review:echo".into());
        assert!(matches!(
            inspect_definitions(&with_grant).await,
            Err(Error::Denied(
                "extension discovery cannot grant tools or hooks"
            ))
        ));
        frame["result"]["definitions"][0]["result_schema"] = json!({"properties":[]});
        assert!(matches!(
            inspect_definitions(&options(&frame)).await,
            Err(Error::Denied("extension JSON Schema invalid/unresolvable"))
        ));
        frame["result"]["definitions"] = json!([]);
        frame["result"]["revision"] = json!("other");
        assert!(matches!(
            inspect_definitions(&options(&frame)).await,
            Err(Error::Denied(
                "extension manifest does not match selected ID/revision"
            ))
        ));
        frame["id"] = json!("h:2");
        assert!(matches!(
            inspect_definitions(&options(&frame)).await,
            Err(Error::Protocol("invalid ABI 3 describe reply"))
        ));
    }
}
