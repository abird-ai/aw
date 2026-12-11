//! Independent Rust process extension fixture / minimal SDK consumer.
//! No linking to Agent internals, credentials, SQLite or aw's runtime.
#![forbid(unsafe_code)]
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

const MAX_FRAME: usize = 256 * 1024;

/// Read one complete line without an unbounded allocation. Do not use
/// BufRead::lines here: that grows an owned String before a length check.
fn bounded_line(reader: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return if line.is_empty() {
                Ok(None)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "unterminated extension request",
                ))
            };
        }
        let size = available
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(available.len(), |index| index + 1);
        if line.len().saturating_add(size) > MAX_FRAME {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "extension request exceeds 256 KiB",
            ));
        }
        line.extend_from_slice(&available[..size]);
        reader.consume(size);
        if line.last() == Some(&b'\n') {
            return Ok(Some(line));
        }
    }
}

fn fields(value: &Value, names: &[&str]) -> bool {
    value.as_object().is_some_and(|obj| {
        obj.len() == names.len() && names.iter().all(|key| obj.contains_key(*key))
    })
}

fn dispatch(method: &str, p: &Value) -> Option<Value> {
    let args = &p["arguments"];
    match method {
        "describe" if fields(p, &[]) => Some(json!({
            "protocol":2,"name":"rust-hello","revision":"v1",
            "tools":[{"name":"echo","description":"Echo bounded user-selected text (external effect not assumed read-only)",
                "input_schema":{"type":"object","properties":{"message":{"type":"string","maxLength":80}},
                    "required":["message"],"additionalProperties":false}}],
            "hooks":["prompt","tool.call","tool.result"],
            "prompts":[{"name":"hello","description":"Generate inert prompt text", "arguments":["name"]}]
        })),
        "tool.execute"
            if fields(p, &["name", "turn", "arguments"])
                && p["name"] == "echo"
                && p["turn"].is_u64()
                && fields(args, &["message"]) =>
        {
            let message = args["message"]
                .as_str()
                .filter(|s| s.chars().count() <= 80)?;
            Some(json!({"content":format!("extension-ok: {message}"),"is_error":false}))
        }
        "prompt.render"
            if fields(p, &["name", "arguments"])
                && p["name"] == "hello"
                && fields(args, &["name"]) =>
        {
            let name = args["name"]
                .as_str()
                .filter(|s| s.len() <= 2048 && !s.contains('\0'))?;
            Some(json!({"text":format!("Hello, {name}! (untrusted extension data)")}))
        }
        "prompt" if fields(p, &["turn", "prompt"]) && p["turn"].is_u64() => {
            Some(json!({"allow": !p["prompt"].as_str()?.contains("DENY_BEFORE_PROMPT")}))
        }
        "tool.call"
            if fields(p, &["turn", "tool", "id", "arguments", "effect"])
                && p["turn"].is_u64()
                && p["tool"].is_string()
                && p["id"].is_string()
                && args.is_object()
                && matches!(
                    p["effect"].as_str(),
                    Some("read" | "write" | "process" | "control" | "unknown")
                ) =>
        {
            Some(json!({"allow":args["message"].as_str() != Some("DENY_BEFORE_TOOL")}))
        }
        "tool.result"
            if fields(p, &["turn", "tool", "id", "content", "is_error"])
                && p["turn"].is_u64()
                && p["tool"].is_string()
                && p["id"].is_string()
                && p["content"].is_string()
                && p["is_error"].is_boolean() =>
        {
            Some(json!({"allow":true}))
        }
        _ => None,
    }
}

fn serve(mut input: impl BufRead, mut stdout: impl Write) -> io::Result<()> {
    let mut last = 0;
    while let Some(line) = bounded_line(&mut input)? {
        let Ok(request) = serde_json::from_slice::<Value>(&line) else {
            break;
        };
        let (Some(id), Some(method)) = (request["id"].as_u64(), request["method"].as_str()) else {
            break;
        };
        if !fields(&request, &["v", "id", "method", "params"])
            || request["v"].as_u64() != Some(2)
            || id <= last
            || (last == 0) != (method == "describe")
        {
            break;
        }
        last = id;
        let result = dispatch(method, &request["params"]);
        let ok = result.is_some();
        serde_json::to_writer(&mut stdout, &json!({"v":2,"id":id,"ok":ok,"result":result}))?;
        stdout.write_all(b"\n")?;
        stdout.flush()?;
        if !ok {
            break;
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    serve(io::stdin().lock(), io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn only_described_fresh_calls_run_and_veto_is_a_valid_reply() {
        let req = |id, method: &str, params| json!({"v":2,"id":id,"method":method,"params":params});
        let describe = req(1, "describe", json!({}));
        let echo = |id, message: &str| {
            req(
                id,
                "tool.execute",
                json!({"name":"echo","turn":1,"arguments":{"message":message}}),
            )
        };
        let run = |requests: &[Value]| {
            let mut input = Vec::new();
            for request in requests {
                serde_json::to_writer(&mut input, request).unwrap();
                input.push(b'\n');
            }
            let mut output = Vec::new();
            serve(&input[..], &mut output).unwrap();
            serde_json::Deserializer::from_slice(&output)
                .into_iter::<Value>()
                .collect::<serde_json::Result<Vec<_>>>()
                .unwrap()
        };
        assert!(run(&[echo(1, "not described"), describe.clone()]).is_empty());
        let veto = req(2, "prompt", json!({"turn":1,"prompt":"DENY_BEFORE_PROMPT"}));
        let accepted = run(&[
            describe.clone(),
            veto,
            echo(4, "once"),
            echo(4, "duplicate"),
            echo(5, "queued"),
        ]);
        assert_eq!(accepted.len(), 3);
        assert_eq!(
            accepted[1],
            json!({"v":2,"id":2,"ok":true,"result":{"allow":false}})
        );
        assert_eq!(accepted[2]["result"]["content"], "extension-ok: once");
        for bad in [
            echo(2, &"é".repeat(81)),
            req(
                2,
                "prompt.render",
                json!({"name":"other","arguments":{"name":"Ada"}}),
            ),
            req(2, "tool.result", json!({"turn":1})),
        ] {
            let replies = run(&[describe.clone(), bad, echo(3, "queued")]);
            assert_eq!(replies.len(), 2);
            assert_eq!(replies[1], json!({"v":2,"id":2,"ok":false,"result":null}));
        }
    }

    #[test]
    fn bounded_framing_preserves_next_request_without_read_ahead() {
        let mut input = Cursor::new(b"{\"v\":1}\n{\"v\":1}\n".to_vec());
        assert_eq!(bounded_line(&mut input).unwrap().unwrap(), b"{\"v\":1}\n");
        assert_eq!(bounded_line(&mut input).unwrap().unwrap(), b"{\"v\":1}\n");
        assert!(bounded_line(&mut input).unwrap().is_none());
    }

    #[test]
    fn oversized_unterminated_lines_fail_closed() {
        let mut big = vec![b'x'; MAX_FRAME + 1];
        big.push(b'\n');
        let mut input = Cursor::new(big);
        assert_eq!(
            bounded_line(&mut input).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let mut input = Cursor::new(b"{\"v\":1}".to_vec());
        assert_eq!(
            bounded_line(&mut input).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }
}
