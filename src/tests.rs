use crate::{
    AssetProvider, MAX_TEXT_BYTES,
    operations::{self, AssetAccess, Attachment, SendInput, Source},
};
use dekopon_provider_sdk::{
    CommandRunOutcome, EffectKind,
    asset::{AssetError, AssetErrorCode, Encoding, Info},
    provider::{self, Failure},
};
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    io::Cursor,
};

struct Fake {
    calls: RefCell<Vec<&'static str>>,
    data: Vec<u8>,
    cursor: Cell<usize>,
    kind: String,
    stored: Option<u64>,
    fail: Option<&'static str>,
    step: usize,
    encoding: Encoding,
    sent: Cell<bool>,
    requested_names: RefCell<Vec<String>>,
}
impl Fake {
    fn new(kind: &str, data: &[u8]) -> Self {
        Self {
            calls: RefCell::new(Vec::new()),
            data: data.to_vec(),
            cursor: Cell::new(0),
            kind: kind.into(),
            stored: Some(data.len() as u64),
            fail: None,
            step: 997,
            encoding: Encoding::Identity,
            sent: Cell::new(false),
            requested_names: RefCell::new(Vec::new()),
        }
    }
    fn record(&self, name: &'static str) {
        self.calls.borrow_mut().push(name);
    }
    fn metadata(&self, attached: bool) -> Info {
        Info {
            id: if attached { None } else { Some(7) },
            content_type: self.kind.clone(),
            encoding: self.encoding,
            stored_bytes: self.stored,
            seekable: true,
            origin: "chat".into(),
            sent: self.sent.get(),
        }
    }
    fn check(&self, name: &'static str) -> Result<(), AssetError> {
        self.record(name);
        if self.fail == Some(name) {
            return Err(AssetError {
                code: AssetErrorCode::Denied,
                message: "fake host denial".into(),
            });
        }
        Ok(())
    }
}
impl AssetAccess for Fake {
    type Handle = bool;
    type Writer = ();
    fn open(&self, reference: &str) -> Result<bool, AssetError> {
        assert_eq!(reference, "chat-asset:7");
        self.check("open")?;
        Ok(false)
    }
    fn info(&self, attached: &bool) -> Info {
        self.record("info");
        self.metadata(*attached)
    }
    fn read(&self, _: &bool, buf: &mut [u8]) -> Result<usize, AssetError> {
        self.check("read")?;
        let start = self.cursor.get();
        let n = buf.len().min(self.step).min(self.data.len() - start);
        buf[..n].copy_from_slice(&self.data[start..start + n]);
        self.cursor.set(start + n);
        Ok(n)
    }
    fn remove(&self, _: &bool) -> Result<(), AssetError> {
        self.check("remove")
    }
    fn send(&self, attached: &bool) -> Result<(), AssetError> {
        assert!(!attached);
        self.check("send")?;
        self.sent.set(true);
        Ok(())
    }
    fn send_as(&self, attached: &bool, name: &str) -> Result<(), AssetError> {
        assert!(!attached);
        self.requested_names.borrow_mut().push(name.into());
        self.check("send_as")?;
        if name.contains('/') {
            return Err(AssetError {
                code: AssetErrorCode::Denied,
                message: "Remove slashes and backslashes from the file name.".into(),
            });
        }
        self.sent.set(true);
        Ok(())
    }
    fn allocate(&self, _: &str, _: Encoding) -> Result<(), AssetError> {
        self.check("allocate")
    }
    fn write_all(&self, _: &(), bytes: &[u8]) -> Result<(), AssetError> {
        assert_eq!(bytes, self.data);
        self.check("write")
    }
    fn attach(&self, _: ()) -> Result<bool, AssetError> {
        self.check("attach")?;
        Ok(true)
    }
}
fn source() -> Source {
    Source {
        source: "chat-asset:7".into(),
    }
}
fn words(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| (*p).into()).collect()
}
#[test]
fn typed_manifest_and_proposals_preserve_authority() {
    let m = provider::manifest::<AssetProvider>().unwrap();
    assert_eq!(m.id.as_str(), "asset");
    let baseline: serde_json::Value =
        serde_json::from_str(include_str!("../tests/fixtures/capabilities.json")).unwrap();
    assert_eq!(serde_json::to_value(&m.capabilities).unwrap(), baseline);
    assert_eq!(m.capabilities.len(), 6);
    for (cap, name, effect) in m
        .capabilities
        .iter()
        .zip([
            "asset.ls",
            "asset.rm",
            "asset.send",
            "asset.cat",
            "asset.stat",
            "asset.attach",
        ])
        .zip([
            EffectKind::ReadOnly,
            EffectKind::LocalWrite,
            EffectKind::ExternalWrite,
            EffectKind::ReadOnly,
            EffectKind::ReadOnly,
            EffectKind::LocalWrite,
        ])
        .map(|((a, b), c)| (a, b, c))
    {
        assert_eq!(cap.id.as_str(), name);
        assert_eq!(cap.effect, effect);
        assert_eq!(cap.input_schema["additionalProperties"], false);
    }
    for (cmd, piped, cap, input) in [
        (vec!["ls"], false, "asset.ls", json!({})),
        (
            vec!["attach", "--type", "text/plain"],
            true,
            "asset.attach",
            json!({"content_type":"text/plain", "stdin_piped":true}),
        ),
    ] {
        let CommandRunOutcome::Proposed {
            capability,
            input: got,
            secret_use,
            memory: None,
        } = provider::command::<AssetProvider>(&words(&cmd), piped)
        else {
            panic!("proposal for {cmd:?}")
        };
        assert_eq!(capability.as_str(), cap);
        assert_eq!(got, input);
        assert!(secret_use.is_none());
    }
    assert!(matches!(
        provider::command::<AssetProvider>(&words(&["attach", "--type", "text/plain"]), false),
        CommandRunOutcome::Failed { .. }
    ));
}
fn reference_proposal(args: &[&str]) -> serde_json::Value {
    let CommandRunOutcome::Proposed {
        capability,
        input,
        secret_use: None,
        memory: None,
    } = provider::command::<AssetProvider>(&words(args), false)
    else {
        panic!("expected reference proposal for {args:?}");
    };
    assert_eq!(capability.as_str(), format!("asset.{}", args[0]));
    input
}

fn reference_proposes_and_opens_as_written(command: &str, effect: &str) {
    let input = reference_proposal(&[command, "chat-asset:7"]);
    assert_eq!(input, json!({"source":"chat-asset:7"}));
    let source: Source = serde_json::from_value(input).unwrap();
    let fake = Fake::new("text/plain", b"");
    let mut output = Vec::new();
    match command {
        "cat" => operations::cat(&fake, source, &mut output),
        "stat" => operations::stat(&fake, source, &mut output),
        "rm" => operations::remove(&fake, source, &mut output),
        _ => unreachable!(),
    }
    .unwrap();
    let expected: &[&str] = if command == "cat" {
        &["open", "info", effect]
    } else {
        &["open", effect]
    };
    assert_eq!(*fake.calls.borrow(), expected);
}

fn proposed_send(name: Option<&str>) -> SendInput {
    let mut args = vec!["send", "chat-asset:7"];
    let mut expected = json!({"source":"chat-asset:7"});
    if let Some(name) = name {
        args.extend(["--name", name]);
        expected["name"] = json!(name);
    }
    let input = reference_proposal(&args);
    assert_eq!(input, expected);
    serde_json::from_value(input).unwrap()
}

fn invalid_arguments_fail_without_proposal(command: &str) {
    for argument in ["7", "chat-asset:07", "chat-asset:", "data:text/plain,hi"] {
        let outcome = provider::command::<AssetProvider>(&words(&[command, argument]), false);
        let CommandRunOutcome::Failed { error } = outcome else {
            panic!("{command} {argument} must fail before proposal: {outcome:?}");
        };
        assert_eq!(error.code, "usage");
        assert!(error.message.contains("chat-asset:N"));
    }
}

#[test]
fn cat_proposes_and_opens_reference_as_written() {
    reference_proposes_and_opens_as_written("cat", "read");
}
#[test]
fn stat_proposes_and_opens_reference_as_written() {
    reference_proposes_and_opens_as_written("stat", "info");
}
#[test]
fn send_proposes_and_opens_reference_as_written() {
    for (name, method) in [(Some("días hábiles.txt"), "send_as"), (None, "send")] {
        let fake = Fake::new("text/plain", b"hello");
        let mut out = Vec::new();
        operations::send(&fake, proposed_send(name), &mut out).unwrap();
        assert_eq!(*fake.calls.borrow(), ["open", "info", method]);
        assert_eq!(*fake.requested_names.borrow(), name.as_slice());
        assert_eq!(out, b"{\"queued\":\"chat-asset:7\"}\n");
    }
}
#[test]
fn rm_proposes_and_opens_reference_as_written() {
    reference_proposes_and_opens_as_written("rm", "remove");
}
#[test]
fn cat_invalid_arguments_fail_without_proposal() {
    invalid_arguments_fail_without_proposal("cat");
}
#[test]
fn stat_invalid_arguments_fail_without_proposal() {
    invalid_arguments_fail_without_proposal("stat");
}
#[test]
fn send_invalid_arguments_fail_without_proposal() {
    invalid_arguments_fail_without_proposal("send");
    let args = words(&["send", "chat-asset:07", "--name", "days.txt"]);
    let CommandRunOutcome::Failed { error } = provider::command::<AssetProvider>(&args, false)
    else {
        panic!("expected invalid reference to fail before proposal");
    };
    assert_eq!(error.code, "usage");
    assert!(error.message.contains("chat-asset:N"));

    let args = words(&["send", "chat-asset:7", "--name"]);
    let CommandRunOutcome::Rendered { status, stderr, .. } =
        provider::command::<AssetProvider>(&args, false)
    else {
        panic!("expected missing name to fail before proposal");
    };
    assert_eq!(status, 2);
    assert!(
        stderr.contains("a value is required for '--name <FILE>'"),
        "{stderr}"
    );
}
#[test]
fn rm_invalid_arguments_fail_without_proposal() {
    invalid_arguments_fail_without_proposal("rm");
}

#[test]
fn attach_refuses_invalid_utf8_and_overlong_before_effects() {
    for data in [vec![0xff], vec![b'x'; MAX_TEXT_BYTES + 1]] {
        let fake = Fake::new("text/plain", &data);
        let mut output = Vec::new();
        assert!(
            operations::attach_from(
                &fake,
                Attachment {
                    content_type: "text/plain".into(),
                    stdin_piped: true
                },
                Cursor::new(data),
                &mut output
            )
            .is_err()
        );
        assert!(fake.calls.borrow().is_empty());
        assert!(output.is_empty());
    }
    for text in ["", "héllo"] {
        let fake = Fake::new("text/plain", text.as_bytes());
        let mut out = Vec::new();
        operations::attach_from(
            &fake,
            Attachment {
                content_type: "text/plain".into(),
                stdin_piped: true,
            },
            Cursor::new(text),
            &mut out,
        )
        .unwrap();
        assert_eq!(
            *fake.calls.borrow(),
            ["allocate", "write", "attach", "info"]
        );
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&out).unwrap()["attached"]["id"],
            json!(null)
        );
    }
}
#[test]
fn send_remove_and_cat_keep_distinct_effects_and_raw_text() {
    let fake = Fake::new("text/plain", b"hello");
    let mut out = Vec::new();
    operations::remove(&fake, source(), &mut out).unwrap();
    assert_eq!(*fake.calls.borrow(), ["open", "remove"]);
    fake.calls.borrow_mut().clear();
    out.clear();
    operations::send(&fake, proposed_send(None), &mut out).unwrap();
    assert_eq!(*fake.calls.borrow(), ["open", "info", "send"]);
    fake.calls.borrow_mut().clear();
    out.clear();
    operations::cat(&fake, source(), &mut out).unwrap();
    assert_eq!(out, b"hello");
    for kind in ["image/png", "application/pdf"] {
        let bad = Fake::new(kind, b"private");
        let mut out = Vec::new();
        let error = operations::cat(&bad, source(), &mut out).unwrap_err();
        assert_eq!(error.code().as_str(), "binary-content");
        assert_eq!(
            error.to_string(),
            format!("asset cat refuses content type {kind}")
        );
        assert!(out.is_empty());
        assert_eq!(*bad.calls.borrow(), ["open", "info"]);
    }
    for stored in [None, Some(u64::MAX), Some(0)] {
        let mut beyond = Fake::new("text/plain", &vec![b'x'; MAX_TEXT_BYTES + 1]);
        beyond.stored = stored;
        let mut out = Vec::new();
        operations::cat(&beyond, source(), &mut out).unwrap();
        assert_eq!(out, beyond.data);
    }
}

fn answer_text(len: usize) -> Vec<u8> {
    let last = b"ANSWER=42\n";
    let mut text = Vec::with_capacity(len);
    let mut line = 0;
    while text.len() + last.len() < len {
        let room = len - last.len() - text.len();
        let body = format!("line {line:06} {}", "x".repeat(48));
        let take = (body.len() + 1).min(room);
        text.extend_from_slice(&body.as_bytes()[..take - 1]);
        text.push(b'\n');
        line += 1;
    }
    text.extend_from_slice(last);
    assert_eq!(text.len(), len);
    assert!(text.split(|b| *b == b'\n').all(|l| l.len() <= 64));
    text
}

#[test]
fn cat_streams_text_past_the_attach_bound_byte_for_byte() {
    for len in [131_073, 262_145] {
        let text = answer_text(len);
        assert!(text.iter().filter(|b| **b == b'\n').count() > 2_000);
        let fake = Fake::new("text/plain", &text);
        let mut out = Vec::new();
        operations::cat(&fake, source(), &mut out).unwrap();
        assert_eq!(out, text);
        assert!(out.ends_with(b"ANSWER=42\n"));
    }
}

#[test]
fn cat_carries_characters_split_across_chunk_edges() {
    let text = "x🦀é€\n".repeat(4_000);
    for step in [1, 2, 3, 5, 7, 997, 8_192] {
        let mut fake = Fake::new("text/plain", text.as_bytes());
        fake.step = step;
        let mut out = Vec::new();
        operations::cat(&fake, source(), &mut out).unwrap();
        assert_eq!(out, text.as_bytes(), "step {step}");
    }
    let mut fake = Fake::new("text/plain; charset=utf-8", text.as_bytes());
    fake.encoding = Encoding::Base64;
    fake.step = 3;
    let mut out = Vec::new();
    operations::cat(&fake, source(), &mut out).unwrap();
    assert_eq!(out, text.as_bytes());
}

#[test]
fn cat_refuses_invalid_utf8_naming_the_decoded_offset() {
    let message = "asset cat requires UTF-8; no transcoding is performed";
    let bad = Fake::new("text/plain", &[0xff, b'a']);
    let mut out = Vec::new();
    let error = operations::cat(&bad, source(), &mut out).unwrap_err();
    assert_eq!(error.code().as_str(), "invalid-text");
    assert_eq!(
        error.to_string(),
        format!("{message} (invalid byte at decoded offset 0)")
    );
    assert!(out.is_empty());
    let mut data = vec![b'a'; 10_000];
    data.push(0xff);
    data.extend_from_slice(b"after");
    let late = Fake::new("text/plain", &data);
    let mut out = Vec::new();
    let error = operations::cat(&late, source(), &mut out).unwrap_err();
    assert_eq!(error.code().as_str(), "invalid-text");
    assert_eq!(
        error.to_string(),
        format!("{message} (invalid byte at decoded offset 10000)")
    );
    assert!(!out.is_empty());
    assert!(out.len() <= 10_000);
    assert!(data.starts_with(&out));
    for (data, step) in [
        (&b"ab\xf0\x9f"[..], 997),
        (&b"ab\xf0\x9f"[..], 3),
        (&b"ab\xf0\x9fzz"[..], 3),
    ] {
        let mut cut = Fake::new("text/plain", data);
        cut.step = step;
        let mut out = Vec::new();
        let error = operations::cat(&cut, source(), &mut out).unwrap_err();
        assert_eq!(error.code().as_str(), "invalid-text");
        assert_eq!(
            error.to_string(),
            format!("{message} (invalid byte at decoded offset 2)")
        );
        assert!(out.is_empty(), "step {step}: {out:?}");
    }
    let mut late = vec![b'a'; 2_000];
    late.extend_from_slice(b"\xf0\x9f");
    let mut cut = Fake::new("text/plain", &late);
    cut.step = 1_000;
    let mut out = Vec::new();
    let error = operations::cat(&cut, source(), &mut out).unwrap_err();
    assert_eq!(
        error.to_string(),
        format!("{message} (invalid byte at decoded offset 2000)")
    );
    assert_eq!(out, vec![b'a'; 2_000]);
}

struct ClosesAfter(usize);
impl std::io::Write for ClosesAfter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.0 == 0 {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        }
        let n = bytes.len().min(self.0);
        self.0 -= n;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn cat_stops_reading_when_stdout_closes() {
    let text = answer_text(262_145);
    let fake = Fake::new("text/plain", &text);
    operations::cat(&fake, source(), &mut ClosesAfter(10)).unwrap();
    assert_eq!(*fake.calls.borrow(), ["open", "info", "read"]);
    assert!(fake.cursor.get() < text.len());
}

#[test]
fn stat_prints_metadata_and_source_without_reading() {
    let fake = Fake::new("text/plain", b"private bytes");
    let mut out = Vec::new();
    operations::stat(&fake, source(), &mut out).unwrap();
    assert_eq!(*fake.calls.borrow(), ["open", "info"]);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&out).unwrap(),
        json!({"id": 7, "content_type": "text/plain", "encoding": "identity", "bytes": 13,
            "seekable": true, "origin": "chat", "sent": false, "source": "chat-asset:7"})
    );
    assert!(out.ends_with(b"\n"));
}

#[test]
fn stat_reports_decoded_base64_size_without_reading() {
    for (stored, expected) in [
        (Some(16), json!(12)),
        (Some(0), json!(0)),
        (None, json!(null)),
    ] {
        let mut fake = Fake::new("image/png", &[]);
        fake.encoding = Encoding::Base64;
        fake.stored = stored;
        let mut out = Vec::new();
        operations::stat(&fake, source(), &mut out).unwrap();
        assert_eq!(*fake.calls.borrow(), ["open", "info"]);
        let value: serde_json::Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(value["encoding"], "base64");
        assert_eq!(value.get("bytes"), Some(&expected));
    }
}

#[test]
fn send_reports_queued_once_then_already_sent() {
    let fake = Fake::new("text/plain", b"hello");
    for (name, method, receipt) in [
        (
            Some("days.txt"),
            "send_as",
            "{\"queued\":\"chat-asset:7\"}\n",
        ),
        (
            Some("new.txt"),
            "send_as",
            "{\"already_sent\":\"chat-asset:7\"}\n",
        ),
        (None, "send", "{\"already_sent\":\"chat-asset:7\"}\n"),
    ] {
        fake.calls.borrow_mut().clear();
        let mut out = Vec::new();
        operations::send(&fake, proposed_send(name), &mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), receipt);
        assert_eq!(*fake.calls.borrow(), ["open", "info", method]);
    }
}

#[test]
fn send_preserves_name_refusal_without_retry_or_receipt() {
    for sent in [false, true] {
        let fake = Fake::new("text/plain", b"hello");
        fake.sent.set(sent);
        let mut out = Vec::new();
        let input = proposed_send(Some("dir/days.txt"));
        let error = operations::send(&fake, input, &mut out).unwrap_err();
        assert_eq!(error.code().as_str(), "denied");
        assert_eq!(
            error.to_string(),
            "Remove slashes and backslashes from the file name."
        );
        assert_eq!(*fake.calls.borrow(), ["open", "info", "send_as"]);
        assert_eq!(*fake.requested_names.borrow(), ["dir/days.txt"]);
        assert!(out.is_empty());
    }
}

#[test]
fn send_of_an_already_sent_file_still_reports_a_host_refusal() {
    let mut fake = Fake::new("text/plain", b"hello");
    fake.sent.set(true);
    fake.fail = Some("send");
    let mut out = Vec::new();
    let error = operations::send(&fake, proposed_send(None), &mut out).unwrap_err();
    assert_eq!(error.code().as_str(), "denied");
    assert!(out.is_empty());
}

fn rendered_help(command: &[&str]) -> String {
    let CommandRunOutcome::Rendered { stdout, status, .. } =
        provider::command::<AssetProvider>(&words(command), false)
    else {
        panic!("expected rendered help for {command:?}");
    };
    assert_eq!(status, 0);
    stdout
}

#[test]
fn help_shows_how_to_find_and_reference_chat_files() {
    for command in [&["--help"][..], &["ls", "--help"][..]] {
        let stdout = rendered_help(command);
        assert!(stdout.len() < 2048, "{command:?}: {} bytes", stdout.len());
        for line in [
            "asset ls lists every file in this chat, newest first.",
            "number, name, type and size",
            "asset ls | grep -i pdf",
            "Pass the number to other commands as chat-asset:N",
            "asset stat chat-asset:7",
        ] {
            assert!(
                stdout.contains(line),
                "{command:?} lacks {line:?}: {stdout}"
            );
        }
    }
}

#[test]
fn send_help_shows_name_and_duplicate_behavior() {
    assert!(rendered_help(&["--help"]).contains("--name"));
    let stdout = rendered_help(&["send", "--help"]);
    assert!(stdout.contains("asset send chat-asset:7 --name days.txt"));
    assert!(stdout.contains("already_sent and keeps the first name"));
}

#[test]
fn cat_help_shows_pipeline_examples() {
    let stdout = rendered_help(&["cat", "--help"]);
    for example in [
        "asset cat chat-asset:7 | grep -n 'needle'",
        "asset cat chat-asset:7 | sed -n '39990,40010p'",
        "asset cat chat-asset:7 | tail -n 50",
    ] {
        assert!(stdout.contains(example), "{stdout}");
    }
}

#[test]
fn malformed_references_and_mime_are_refused_before_imports() {
    let fake = Fake::new("text/plain", b"hello");
    let mut output = Vec::new();
    for reference in [
        "data:text/plain,hi",
        "chat-asset:",
        "chat-asset:07",
        "chat-asset:+7",
        "chat-asset:7\n",
        "chat-asset:٧",
        "chat-asset:18446744073709551616",
    ] {
        for call in [
            operations::remove as fn(&Fake, Source, &mut Vec<u8>) -> _,
            |fake, input, out| {
                operations::send(
                    fake,
                    SendInput {
                        source: input.source,
                        name: Some("days.txt".into()),
                    },
                    out,
                )
            },
            operations::cat,
            operations::stat,
        ] {
            let error = call(
                &fake,
                Source {
                    source: reference.into(),
                },
                &mut output,
            )
            .unwrap_err();
            assert_eq!(error.code().as_str(), "invalid-input");
        }
    }
    for value in ["chat-asset:0", "chat-asset:18446744073709551615"] {
        operations::validate_reference(value).unwrap();
    }
    for mime in ["image/*", "text/plain\r\nx:y", "", &"a".repeat(256)] {
        let error = operations::attach_from(
            &fake,
            Attachment {
                content_type: mime.into(),
                stdin_piped: true,
            },
            Cursor::new(b"hello"),
            &mut output,
        )
        .unwrap_err();
        assert_eq!(error.code().as_str(), "invalid-input");
        assert!(matches!(
            provider::command::<AssetProvider>(&words(&["attach", "--type", mime]), true),
            CommandRunOutcome::Failed { .. }
        ));
    }
    assert!(fake.calls.borrow().is_empty());
    assert!(output.is_empty());
}

#[test]
fn cat_accepts_utf8_text_and_structured_media_types() {
    for kind in [
        "text/plain; charset=utf-8",
        "application/json",
        "application/problem+json",
        "application/xml",
        "application/atom+xml",
        "application/javascript",
    ] {
        let fake = Fake::new(kind, "🦀\n".repeat(1000).as_bytes());
        let mut out = Vec::new();
        operations::cat(&fake, source(), &mut out).unwrap();
        assert_eq!(out, "🦀\n".repeat(1000).as_bytes());
    }
}

const SVG_SOURCE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE svg [<!ENTITY rev "bbbbbbbbbbbb">]>
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">
  <title>Diagram B &rev;</title>
  <script>alert("not run")</script>
  <image href="https://example.invalid/remote.png" xlink:href="file:///etc/passwd"/>
</svg>
"#;

#[test]
fn cat_returns_svg_source_verbatim_without_resolving_it() {
    for kind in ["image/svg+xml", "image/svg+xml; charset=utf-8"] {
        let fake = Fake::new(kind, SVG_SOURCE.as_bytes());
        let mut out = Vec::new();
        operations::cat(&fake, source(), &mut out).unwrap();
        assert_eq!(out, SVG_SOURCE.as_bytes());
        assert!(
            fake.calls
                .borrow()
                .iter()
                .all(|call| matches!(*call, "open" | "info" | "read"))
        );
    }
    let mut large = SVG_SOURCE.as_bytes().to_vec();
    large.resize(MAX_TEXT_BYTES + 1, b' ');
    let fake = Fake::new("image/svg+xml", &large);
    let mut out = Vec::new();
    operations::cat(&fake, source(), &mut out).unwrap();
    assert_eq!(out, large);
    let fake = Fake::new("image/svg+xml", b"<svg>\xff</svg>");
    let mut out = Vec::new();
    let error = operations::cat(&fake, source(), &mut out).unwrap_err();
    assert_eq!(error.code().as_str(), "invalid-text");
    assert!(out.is_empty());
    for kind in [
        "image/svg+xml-extra",
        "image/png",
        "image/heic",
        "image/svg",
    ] {
        let fake = Fake::new(kind, SVG_SOURCE.as_bytes());
        let mut out = Vec::new();
        let error = operations::cat(&fake, source(), &mut out).unwrap_err();
        assert_eq!(error.code().as_str(), "binary-content", "{kind}");
        assert!(out.is_empty());
        assert_eq!(*fake.calls.borrow(), ["open", "info"]);
    }
    let long = format!(
        "image/svg+xml; x={}",
        "a".repeat(256 - "image/svg+xml; x=".len())
    );
    assert_eq!(long.len(), 256);
    for kind in ["image/svg+xml; x=*", long.as_str()] {
        let fake = Fake::new(kind, SVG_SOURCE.as_bytes());
        let mut out = Vec::new();
        let error = operations::cat(&fake, source(), &mut out).unwrap_err();
        assert_eq!(error.code().as_str(), "invalid-input", "{kind}");
        assert!(out.is_empty());
        assert_eq!(*fake.calls.borrow(), ["open", "info"]);
    }
}

#[test]
fn host_failures_preserve_code_and_stop_later_effects() {
    for (operation, failing, expected) in [
        ("rm", "open", &["open"][..]),
        ("rm", "remove", &["open", "remove"][..]),
        ("send", "send", &["open", "info", "send"][..]),
        ("cat", "read", &["open", "info", "read"][..]),
        ("attach", "allocate", &["allocate"][..]),
        ("attach", "write", &["allocate", "write"][..]),
        ("attach", "attach", &["allocate", "write", "attach"][..]),
    ] {
        let mut fake = Fake::new("text/plain", b"hi");
        fake.fail = Some(failing);
        let mut out = Vec::new();
        let error = match operation {
            "rm" => operations::remove(&fake, source(), &mut out),
            "send" => operations::send(&fake, proposed_send(None), &mut out),
            "cat" => operations::cat(&fake, source(), &mut out),
            "attach" => operations::attach_from(
                &fake,
                Attachment {
                    content_type: "text/plain".into(),
                    stdin_piped: true,
                },
                Cursor::new(b"hi"),
                &mut out,
            ),
            _ => unreachable!(),
        }
        .unwrap_err();
        assert_eq!(error.code().as_str(), "denied");
        assert_eq!(error.to_string(), "fake host denial");
        assert_eq!(*fake.calls.borrow(), expected);
        assert!(out.is_empty());
    }
}
