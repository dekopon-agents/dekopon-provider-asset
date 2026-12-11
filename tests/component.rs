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
                reason: HostCallRejection::AssetCallRejected,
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
    let value: serde_json::Value = serde_json::from_slice(&granted.stdout)?;
    assert_eq!(value["text"], SVG_SOURCE);
    assert_eq!(value["content_type"], "image/svg+xml");
    let denied =
        Harness::<AssetProvider>::get(&path).call("asset.cat", json!({"source":"chat-asset:7"}));
    let HarnessError::Invocation(failure) = denied.expect_err("no asset access") else {
        panic!("expected invocation failure from broker host");
    };
    assert!(
        matches!(
            failure.error.as_ref(),
            BrokerHostError::HostCallRejected {
                reason: HostCallRejection::AssetCallRejected,
                ..
            }
        ),
        "unexpected refusal: {failure:?}"
    );
    Ok(())
}

#[tokio::test]
async fn real_component_proposes_references_as_written() -> Result<(), Box<dyn std::error::Error>> {
    let registry = BrokerProviderRegistry::load([component()], BrokerHostLimits::default()).await?;
    for command in ["cat", "send", "rm"] {
        let outcome = registry
            .run_command("asset", &[command.into(), "chat-asset:7".into()], false)
            .await?;
        let CommandRunOutcome::Proposed {
            capability,
            input,
            secret_use,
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
