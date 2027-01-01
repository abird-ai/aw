//! One-shot ABI 3 discovery. No registry, callback or invocation scope.

use super::{
    compile_schema, encode_frame, launch::DefinitionSpec, Error, Io, ProcessLaunch, Result,
    HANDSHAKE_TIMEOUT,
};
use aw_control::process_extension::{
    self as wire, Answer, Call, Declaration, HostCall, Manifest, Request, Token,
};
use tokio::time::{timeout_at, Instant};

pub const DEFINITION_ABI: u32 = wire::ABI as u32;

/// Inspect every explicitly selected ABI 3 child. Returns only checked offers;
/// discovery never installs a definition or authorizes a requested port.
pub async fn inspect_definitions<'a>(
    launch: impl Into<ProcessLaunch<'a>>,
) -> Result<Vec<Manifest>> {
    let specs = launch.into().specs()?;
    let mut offers = Vec::with_capacity(specs.len());
    for spec in specs {
        let (_, manifest) = describe(spec, &[], |_| Ok(()), |_, _| ()).await?;
        offers.push(manifest);
    }
    Ok(offers)
}

pub(super) fn frame<T: serde::Serialize>(value: &T) -> Result<Vec<u8>> {
    encode_frame(value).map_err(|_| Error::Limit("cannot encode bounded extension frame"))
}

fn compile(decl: &Declaration) -> Result<(jsonschema::Validator, jsonschema::Validator)> {
    Ok((
        compile_schema(decl.input_schema.get())?,
        compile_schema(decl.result_schema.get())?,
    ))
}

pub(super) async fn describe<'a>(
    spec: DefinitionSpec,
    selected: impl IntoIterator<Item = &'a Declaration>,
    check_offer: impl FnOnce(&[Declaration]) -> Result<()>,
    mut checked: impl FnMut(jsonschema::Validator, jsonschema::Validator),
) -> Result<(Io, Manifest)> {
    let request = Request {
        v: wire::ABI,
        id: Token::new("h:1").expect("constant host request ID"),
        call: Call::Host(HostCall::Describe {
            extension: Token::new(spec.id)
                .map_err(|_| Error::Denied("invalid selected extension ID"))?,
        }),
    };
    let (request, bytes) = request
        .encode_checked()
        .map_err(|_| Error::Limit("cannot encode bounded extension frame"))?;
    let deadline = Instant::now() + HANDSHAKE_TIMEOUT;
    // A host-supplied contract can be rejected before starting any code.
    // Keep validators only for an exact echo, irrespective of offer order.
    let mut prepared = std::collections::BTreeMap::new();
    let selected: Vec<_> = selected.into_iter().collect();
    if !selected.is_empty() {
        aw_control::bounded_json_size(&selected, wire::MAX_MANIFEST_BYTES)
            .map_err(|_| Error::Limit("selected definitions exceed manifest bound"))?;
        for decl in selected {
            decl.validate()
                .map_err(|_| Error::Denied("invalid selected Process declaration"))?;
            prepared.insert(&decl.definition, (decl, compile(decl)?));
        }
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
    }
    let mut io = Io::spawn_in(spec.command, deadline, spec.domain.as_ref()).await?;
    let mut frame = Vec::new();
    timeout_at(deadline, io.exchange_into(&bytes, deadline, &mut frame))
        .await
        .map_err(|_| Error::Timeout)??;
    if !io.reader.buffer().is_empty() {
        return Err(Error::Protocol("unsolicited extension output"));
    }
    let Answer::Manifest(manifest) = request
        .decode_reply(&frame)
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
    // Match host contracts and the complete pin selection before compiling
    // schemas from the child. Wire validation already excluded duplicate IDs.
    let declarations = &manifest.definitions;
    if !prepared.is_empty() {
        let mut matched = 0;
        for declaration in declarations {
            if let Some((expected, _)) = prepared.get(&declaration.definition) {
                if *expected != declaration {
                    return Err(Error::Denied(
                        "Process declaration differs from host contract",
                    ));
                }
                matched += 1;
            }
        }
        if matched != prepared.len() {
            return Err(Error::Denied("selected Process declaration missing"));
        }
    }
    check_offer(declarations)?;
    for declaration in declarations {
        let (input, result) = match prepared.remove(&declaration.definition) {
            Some((_, validators)) => validators,
            None => compile(declaration)?,
        };
        checked(input, result);
    }
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    Ok((io, manifest))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::Options;
    use serde_json::{json, Value};

    #[tokio::test]
    async fn explicit_describe_checks_the_whole_offer_without_enabling_callbacks() {
        // The child only answers the selected ABI, first host ID and extension.
        let program = r#"IFS= read -r req && test "$req" = '{"v":3,"id":"h:1","method":"describe","params":{"extension":"review"}}' && printf '%s\n%s' "$1" "$2""#;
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
        let positional = json!([3, "h:1", true, &frame["result"]]);
        assert!(matches!(
            inspect_definitions(&options(&positional)).await,
            Err(Error::Protocol("invalid ABI 3 describe reply"))
        ));
        assert!(
            selected.parsed().is_err(),
            "not eligible for ABI 2 attachment"
        );
        let mut unsolicited = selected.clone();
        unsolicited.child_args.push("review={".into());
        assert!(matches!(
            inspect_definitions(&unsolicited).await,
            Err(Error::Protocol("unsolicited extension output"))
        ));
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
