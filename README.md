# dekopon-provider-asset

Dekopon conversation assets (Dekopon SDK 0.151.0 from crates.io). Command word: `asset`.
Use a gateway and broker with named send support (0.151.0 or later).
Assets stay in broker-owned handles, not data URLs or byte envelopes. No paths, HTTP, storage,
WASI, subprocesses or environment access. `run-command` only proposes; `invoke` calls the host.

```sh
asset ls
asset cat chat-asset:7 | grep -n 'needle'
asset stat chat-asset:7
asset rm chat-asset:6
asset send chat-asset:7 --name days.txt
printf 'hello\n' | asset attach --type text/plain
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
On today's core the gateway discovers this string leaf and passes its descriptor. On the
asset-lifetime core the broker substitutes the typed reference before `run-command`, giving
the provider the same argument. The provider does not infer whether the word was quoted;
the host's `open` decides whether the frame carried the reference.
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

## Example constraint sets

These definitions are not authorization by themselves: bind the intended subject/route through
normal broker policy. Do not grant writes just to permit listing or reading referenced assets.

```yaml
constraintSets:
  asset.ls:
    provider: asset
    effect: read-only
    risk: Low
    constraints: {}
  asset.cat:
    provider: asset
    effect: read-only
    risk: Low
    constraints: {}
  asset.stat:
    provider: asset
    effect: read-only
    risk: Low
    constraints: {}
  asset.rm:
    provider: asset
    effect: local-write
    risk: Low
    constraints:
      asset: { remove: true }
  asset.send:
    provider: asset
    effect: external-write
    risk: Medium
    constraints:
      asset: { send: true }
  asset.attach:
    provider: asset
    effect: local-write
    risk: Low
    constraints:
      asset: { attach: true }
```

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
