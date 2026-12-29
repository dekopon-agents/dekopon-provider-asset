# dekopon-provider-asset

Dekopon conversation assets (Dekopon SDK 0.151.0 from crates.io). Command word: `asset`.
Use a gateway and broker with named send support (0.151.0 or later).
Assets stay in broker-owned handles, not data URLs or byte envelopes. No paths, HTTP, storage,
WASI, subprocesses or environment access. `run-command` only proposes; `invoke` calls the host.

[Try a reader offline](#try-a-reader-offline) before enabling writes.
In the Dekopon shell, start with a reference supplied to the conversation.

```sh
asset ls
asset cat chat-asset:7
asset stat chat-asset:7
```

| Command | Capability | Effect / risk | Asset constraint |
|---|---|---|---|
| `ls` | `asset.ls` | read-only / low | none |
| `cat chat-asset:N` | `asset.cat` | read-only / low | none |
| `stat chat-asset:N` | `asset.stat` | read-only / low | none |
| `rm chat-asset:N` | `asset.rm` | local-write / low | `remove: true` |
| `send chat-asset:N [--name FILE]` | `asset.send` | external-write / medium | `send: true` |
| `attach --type <mime>` | `asset.attach` | local-write / low | `attach: true` |

Pass `chat-asset:N` as its own unquoted word; `N` is a canonical unsigned 64-bit decimal
number. Bare numbers are usage errors. Reference commands validate the argument and propose
it unchanged: `asset cat chat-asset:7` proposes exactly `{"source":"chat-asset:7"}`.
The gateway supplies the referenced asset and its descriptor. The broker turns the typed
reference into the argument above before `run-command`. The provider cannot tell whether the
word was quoted. The host's `open` checks whether the frame carried the reference.
Listing metadata does not grant access to an unreferenced asset. Direct invokes enforce closed
schemas independently of the manifest. `ls` takes `{}`; `attach` proposes
`{"content_type":"text/plain","stdin_piped":true}` and reads the bytes only at invocation.
Piped input is required for attach (empty text
is allowed); other commands ignore stdin. Attach accepts any concrete MIME label, not wildcards,
up to 255 ASCII bytes with no control bytes. The label is not content sniffing or conversion.

## Results and limits

- `asset ls` lists every file in this chat, newest first, with its number, name, type and size.
  Pipe the list to filter it, as in `asset ls | grep -i pdf`. Pass the number to other commands
  as `chat-asset:N`, for example `asset stat chat-asset:7`. The gateway writes the list.
  Outside a gateway, `asset ls` prints nothing.
- `cat`: the decoded text itself, raw on stdout, streamed in chunks: no envelope and no added
  newline, so output ends where the file does. Select lines with the shell, for example
  `| grep -n`, `| sed -n 'A,Bp'` or `| tail -n 50`; metadata comes from `stat`. Only `text/*`,
  application `json`, `xml`, `javascript`, `x-www-form-urlencoded`, application subtypes ending
  `+json` / `+xml`, or `image/svg+xml`. SVG comes back as its source bytes: never parsed,
  rendered, entity-expanded or reference-resolved. MIME parameters are accepted. Binary types
  are refused with `binary-content` naming the content type, before any byte is read or written.
  Bytes must be UTF-8; no charset transcoding occurs. Validation is incremental: each chunk is
  written only once valid, and a character split across its edge is completed by reading ahead
  first. Invalid UTF-8 is `invalid-text` naming its decoded byte offset; nothing is written when
  it falls in the first chunk, and text from earlier chunks already written stays written.
  There is no provider size limit on `cat`; the shell caps what reaches the model. When stdout's
  reader goes away, `cat` stops reading and the SDK exits 141. Base64 storage is decoded by the
  host.
- `stat`: `{...metadata...,"source":"chat-asset:7"}` for one referenced asset. Metadata includes
  `id`, `content_type`, `encoding`, `bytes`, `seekable`, `origin` and `sent`. `bytes` is the decoded
  size or `null` if unknown. Since `stat` reads no file content, base64 padding can make the
  reported size one or two bytes too large.
- `rm`: `{"removed":"chat-asset:7"}` after host success. Sent assets cannot be removed.
- `asset send chat-asset:7 --name days.txt` requests the file name `days.txt` for this reply.
  Quote names with spaces, as in `--name "días hábiles.txt"`. Use `asset send chat-asset:7` for the default name.
  The provider passes the name unchanged to the host for validation. If the host refuses it,
  correct the name and try again. The provider never retries with a generated name.
  A successful first send prints `{"queued":"chat-asset:7"}`. Delivery can still fail, and
  the chat service can change the name. A valid repeat, even in the same turn, reports
  `{"already_sent":"chat-asset:7"}` and keeps the first name without queuing another copy.
- `attach`: `{"attached":{...metadata...}}`, id `null` until the gateway numbers it. At most
  **131072 UTF-8 stdin bytes**; identity storage via allocate → write_all → attach. No automatic
  send, no `attachments` envelope. The gateway appends the numbered asset note.

Each JSON stdout receipt (`stat`, `rm`, `send` and `attach`) is checked against **1,000,000
serialized bytes** including JSON escaping and its newline. Lower deployment bounds may still refuse.
SDK errors retain their stable code and bounded message in the provider. The broker may instead
report its sticky `asset-call-rejected` refusal; missing descriptors are refused before invoke.
Nothing retries on failure.
The host separately owns grants, 8 MiB decoded assets, five distinct invocation references,
five attached outputs, and delivery limits. `send` queues this turn's reply only; a failed turn
sends nothing. Duplicate sends are host no-ops, reported as `already_sent`; actual delivery and supported MIME types belong
to the gateway transport, not this provider. `allocate` requires configured `assets.rootPath`.

## Try a reader offline

From this checkout, build asset 0.5.0 with the [pinned Rust toolchain](rust-toolchain.toml)
and `wasm-tools` (tested with 1.264.0). Run the [component tests](tests/component.rs) first.
Expect `real_component_reads_without_send_and_attaches_without_delivery ... ok`.
This test reads `hello\n` from a disposable `chat-asset:7`, checks that the host refuses send
on that same input, then pipes the bytes into attach with only the attach flag set.
One attachment comes back and nothing is queued.

```sh
cargo build --locked --release --target wasm32-unknown-unknown --lib
wasm-tools component new target/wasm32-unknown-unknown/release/dekopon_asset_provider.wasm -o asset-provider.wasm
DEKOPON_PROVIDER_COMPONENT="$PWD/asset-provider.wasm" cargo test --locked --test component
```

### Check the broker configuration

The component tests exercise host permissions. To check the manifest, configuration and Cedar
together, use `dekopon-brokerd 0.183.0` on PATH
(`cargo install --locked dekopon-brokerd --version 0.183.0` if needed).
Run this in the same checkout. The check ends with `ok` without starting a service.

```sh
demo=$(mktemp -d /tmp/asset.XXXXXX)
cp asset-provider.wasm "$demo/"
cat >"$demo/broker.yaml" <<EOF
apiVersion: dekopon.dev/brokerd/v1alpha1
socketPath: broker.sock
providers: [asset-provider.wasm]
policiesPath: reader.cedar
identities:
  - uid: $(id -u)
    principal: demo
    attestor: {namespaces: ["drn:fauxlack:user:demo:*"]}
principals:
  reader: {subjects: ["drn:fauxlack:user:demo:reader"]}
capabilities:
  asset:
    constraints: {timeoutMs: 30000}
    capabilities:
      asset.ls: {}
      asset.cat: {}
      asset.stat: {}
EOF
cat >"$demo/reader.cedar" <<'EOF'
@id("session")
permit(principal == Dekopon::Principal::"reader",
       action == Dekopon::Action::"agent.prompt",
       resource == Dekopon::Agent::"example");

@id("assets")
permit(principal == Dekopon::Principal::"reader",
       action in [Dekopon::Action::"asset.ls",
                  Dekopon::Action::"asset.cat",
                  Dekopon::Action::"asset.stat"],
       resource == Dekopon::Provider::"asset");
EOF
chmod 600 "$demo/broker.yaml" "$demo/reader.cedar" "$demo/asset-provider.wasm"
dekopon-brokerd check "$demo/broker.yaml" --materialized
```

Keep this mapping local. A client running as your UID can attest the synthetic `reader`
for a session with agent `example`. The check validates the files without creating a chat.
In a local direct message with the same six-byte input supplied as reference 7,
`asset cat chat-asset:7` prints `hello` and its newline, and `asset stat chat-asset:7`
reports six bytes. Only the gateway writes the metadata rows for `asset ls`.
Listing a number never supplies a file descriptor.

### Opt in to one effect

The broker takes effect and risk from the component. Each action needs both a configured
entry and a Cedar permit. To try attachment, use only the first row. Add the YAML entry
alongside `asset.stat` under `capabilities.asset.capabilities` and append the matching action
to the `@id("assets")` permit's list. Removal and delivery are independent opt-ins.

| Effect | YAML entry | Cedar action |
|---|---|---|
| Attach piped text locally | `asset.attach: {constraints: {asset: {attach: true}}}` | `Dekopon::Action::"asset.attach"` |
| Remove an unsent asset | `asset.rm: {constraints: {asset: {remove: true}}}` | `Dekopon::Action::"asset.rm"` |
| Queue a file for delivery | `asset.send: {constraints: {asset: {send: true}}}` | `Dekopon::Action::"asset.send"` |

For attach, also add this **top-level** block to `broker.yaml` before checking. Use a fresh
directory relative to the config. The broker empties its private asset directory on startup.

```yaml
assets: {rootPath: scratch, maxInFlightBytes: 8388608}
```

Re-run the materialized check. With only attach added, the Dekopon shell command
`printf 'hello\n' | asset attach --type text/plain` returns an `attached` receipt with
`"sent":false`. In both configurations the broker refuses `asset send chat-asset:7` with
`asset.send isn't granted in this chat`. Leave send disabled throughout the exercise.

## Build and validate

Rust 1.100.1, wasm32-unknown-unknown. Use the sibling shared provider-workflows checkout:

```sh
cargo fmt --all -- --check
cargo deny check bans licenses sources advisories
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --target wasm32-unknown-unknown --lib -- -D warnings
../provider-workflows/build.sh
DEKOPON_PROVIDER_COMPONENT="$PWD/asset-provider.wasm" cargo test --locked
```

For a worktree, use the absolute path to `provider-workflows/build.sh`.
Native tests inject a private asset seam and cover bounded stdin, operations and effects.
The component test requires `DEKOPON_PROVIDER_COMPONENT` and fails if unset; it exercises
typed conformance, silent `ls` with and without files, command proposals for
`cat`/`stat`/`send`/`rm`, host refusals including a slash in a requested file name, a real
`cat` of an SVG fixture and a 262,145-byte text streamed byte for byte through the broker host,
exit 141 when stdout closes early, and a real `stat`. Successful `send`/`rm` descriptor paths are
native fake tests, not claimed as end-to-end gateway delivery tests. Shared CI checks imports and
reproducibility. Release tags publish `ghcr.io/dekopon-agents/provider-asset:<version>`.
