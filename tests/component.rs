use dekopon_asset_provider::AssetProvider;
use dekopon_broker_host::{
    BrokerHostError, BrokerHostLimits, BrokerProviderRegistry, CommandRunOutcome, HostCallRejection,
};
use dekopon_provider_sdk_testkit::{AssetConstraints, Harness, HarnessError, conformance};
use serde_json::json;
use std::path::PathBuf;

fn component() -> PathBuf {
    std::env::var_os("DEKOPON_PROVIDER_COMPONENT")
        .expect("DEKOPON_PROVIDER_COMPONENT must point at the freshly built component")
        .into()
}

#[test]
fn real_component_ls_is_silent_with_and_without_files() -> Result<(), Box<dyn std::error::Error>> {
    let path = component();
    for harness in [
        Harness::<AssetProvider>::get(&path),
        Harness::<AssetProvider>::get(&path).asset(7, "text/plain", "hello"),
    ] {
        let result = harness
            .assets(AssetConstraints::default())
            .call("asset.ls", json!({}))?;
        assert_eq!(result.status, 0, "{}", result.stderr);
        assert!(result.stdout.is_empty(), "{:?}", result.stdout);
        assert!(result.stderr.is_empty(), "{}", result.stderr);
    }
    Ok(())
}

#[test]
fn real_component_conforms_and_refuses_ungranted_asset_effects()
-> Result<(), Box<dyn std::error::Error>> {
    let path = component();
    conformance::<AssetProvider>(&path)?;
    let rejected = Harness::<AssetProvider>::get(&path)
        .stdin(b"hello".to_vec())
        .call(
            "asset.attach",
            json!({"content_type":"text/plain", "stdin_piped":true}),
        );
    let HarnessError::Invocation(failure) = rejected.expect_err("no asset grant") else {
        panic!("expected invocation failure from broker host");
    };
    assert!(
        matches!(
            failure.error.as_ref(),
            BrokerHostError::HostCallRejected {
                reason: HostCallRejection::AssetCallRejected(_),
                ..
            }
        ),
        "unexpected refusal: {failure:?}"
    );
    Ok(())
}

const SVG_SOURCE: &str = r#"<!DOCTYPE svg [<!ENTITY rev "bbbbbbbbbbbb">]>
<svg xmlns="http://www.w3.org/2000/svg"><title>Diagram B &rev;</title><script>alert(1)</script><image href="https://example.invalid/x.png"/></svg>
"#;

#[test]
fn real_component_cats_svg_source_when_granted_and_refuses_without_asset_access()
-> Result<(), Box<dyn std::error::Error>> {
    let path = component();
    let granted = Harness::<AssetProvider>::get(&path)
        .asset(7, "image/svg+xml", SVG_SOURCE)
        .assets(AssetConstraints::default())
        .call("asset.cat", json!({"source":"chat-asset:7"}))?;
    assert_eq!(granted.status, 0, "{}", granted.stderr);
    assert_eq!(granted.stdout, SVG_SOURCE.as_bytes());
    let denied =
        Harness::<AssetProvider>::get(&path).call("asset.cat", json!({"source":"chat-asset:7"}));
    let HarnessError::Invocation(failure) = denied.expect_err("no asset access") else {
        panic!("expected invocation failure from broker host");
    };
    assert!(
        matches!(
            failure.error.as_ref(),
            BrokerHostError::HostCallRejected {
                reason: HostCallRejection::AssetCallRejected(_),
                ..
            }
        ),
        "unexpected refusal: {failure:?}"
    );
    Ok(())
}

fn asset_denial(denied: &HarnessError) -> &str {
    let HarnessError::Invocation(failure) = denied else {
        panic!("unexpected send error: {denied:?}");
    };
    let BrokerHostError::HostCallRejected {
        reason: HostCallRejection::AssetCallRejected(error),
        ..
    } = failure.error.as_ref()
    else {
        panic!("unexpected refusal: {failure:?}");
    };
    assert_eq!(error.code.as_str(), "denied");
    &error.message
}

#[test]
fn real_component_reads_without_send_and_attaches_without_delivery()
-> Result<(), Box<dyn std::error::Error>> {
    let path = component();
    let reader = || {
        Harness::<AssetProvider>::get(&path)
            .asset(7, "text/plain", "hello\n")
            .assets(AssetConstraints::default())
    };
    let input = json!({"source":"chat-asset:7"});
    let read = reader().call("asset.cat", input.clone())?;
    assert_eq!(read.status, 0, "{}", read.stderr);
    assert_eq!(read.stdout, b"hello\n");

    let denied = reader()
        .call("asset.send", input)
        .expect_err("no send grant");
    let message = asset_denial(&denied);
    assert!(message.contains("asset.send is not granted"), "{message}");

    let attached = Harness::<AssetProvider>::get(&path)
        .assets(AssetConstraints {
            attach: true,
            ..Default::default()
        })
        .stdin(read.stdout)
        .call(
            "asset.attach",
            json!({"content_type":"text/plain", "stdin_piped":true}),
        )?;
    assert_eq!(attached.status, 0, "{}", attached.stderr);
    assert_eq!(attached.assets.attached.len(), 1);
    assert_eq!(attached.assets.attached[0].bytes, 6);
    assert!(attached.assets.sent.is_empty());
    Ok(())
}

#[test]
fn real_component_passes_name_to_host_for_validation() {
    let result = Harness::<AssetProvider>::get(component())
        .asset(7, "text/plain", "hello")
        .assets(AssetConstraints {
            send: true,
            ..Default::default()
        })
        .call(
            "asset.send",
            json!({"source":"chat-asset:7","name":"dir/days.txt"}),
        );
    assert_eq!(
        asset_denial(&result.expect_err("slash in file name")),
        "Remove slashes and backslashes from the file name."
    );
}

fn answer_text(len: usize) -> Vec<u8> {
    let mut text: Vec<u8> = (0..)
        .flat_map(|line| format!("line {line:06} {}\n", "x".repeat(48)).into_bytes())
        .take(len - "ANSWER=42\n".len())
        .collect();
    text.extend_from_slice(b"ANSWER=42\n");
    text
}

#[test]
fn real_component_streams_large_text_byte_for_byte() -> Result<(), Box<dyn std::error::Error>> {
    let path = component();
    let text = answer_text(262_145);
    assert_eq!(text.len(), 262_145);
    let streamed = Harness::<AssetProvider>::get(&path)
        .asset(7, "text/plain", text.clone())
        .assets(AssetConstraints::default())
        .call("asset.cat", json!({"source":"chat-asset:7"}))?;
    assert_eq!(streamed.status, 0, "{}", streamed.stderr);
    assert!(streamed.stdout == text, "stdout differs from the source");
    let split = "x🦀é€\n".repeat(4_000).into_bytes();
    assert!(std::str::from_utf8(&split[..8_192]).is_err());
    let streamed = Harness::<AssetProvider>::get(&path)
        .asset(7, "text/plain", split.clone())
        .assets(AssetConstraints::default())
        .call("asset.cat", json!({"source":"chat-asset:7"}))?;
    assert_eq!(streamed.status, 0, "{}", streamed.stderr);
    assert!(streamed.stdout == split, "split characters differ");
    let closed = Harness::<AssetProvider>::get(&path)
        .asset(7, "text/plain", text)
        .assets(AssetConstraints::default())
        .close_stdout_after(10)
        .call("asset.cat", json!({"source":"chat-asset:7"}))?;
    assert_eq!(closed.status, 141, "{}", closed.stderr);
    let stat = Harness::<AssetProvider>::get(&path)
        .asset(7, "text/plain", "hello")
        .assets(AssetConstraints::default())
        .call("asset.stat", json!({"source":"chat-asset:7"}))?;
    assert_eq!(stat.status, 0, "{}", stat.stderr);
    let value: serde_json::Value = serde_json::from_slice(&stat.stdout)?;
    assert_eq!(value["source"], "chat-asset:7");
    assert_eq!(value["content_type"], "text/plain");
    assert_eq!(value["bytes"], 5);
    Ok(())
}

#[tokio::test]
async fn real_component_proposes_references_as_written() -> Result<(), Box<dyn std::error::Error>> {
    let registry = BrokerProviderRegistry::load([component()], BrokerHostLimits::default()).await?;
    for command in ["cat", "stat", "send", "rm"] {
        let outcome = registry
            .run_command("asset", &[command.into(), "chat-asset:7".into()], false)
            .await?;
        let CommandRunOutcome::Proposed {
            capability,
            input,
            secret_use,
            memory: None,
        } = outcome
        else {
            panic!("expected reference proposal for {command}: {outcome:?}");
        };
        assert_eq!(capability.as_str(), format!("asset.{command}"));
        assert_eq!(input, json!({"source":"chat-asset:7"}));
        assert!(secret_use.is_none());
    }
    Ok(())
}
