# Files for Dekopon

Gives a [Dekopon](https://github.com/dekopon-agents/dekopon) agent the command `asset`: list the files of
its chat and read one. If you grant them separately, it can also save text as a new file, take a file off
the list, and send one to the chat.

## Install

Use Dekopon 0.151.0 or later and its matching [starter](https://github.com/dekopon-agents/dekopon#try-it).
Work in the directory `render.py` made.

1. Download the plugin and check it.

   ```sh
   cd providers
   base=https://github.com/dekopon-agents/dekopon-provider-asset/releases/latest/download
   curl -fsSLO "$base/asset-provider.wasm"
   curl -fsSLO "$base/asset-provider.wasm.sha256"
   shasum -a 256 -c asset-provider.wasm.sha256
   chmod 600 asset-provider.wasm
   cd ..
   ```

2. In `broker.yaml`, add this under `providers:`

   ```yaml
     - providers/asset-provider.wasm
   ```

   and this under `capabilities:`, with its indentation.

   ```yaml
     asset:
       constraints: {timeoutMs: 30000}
       capabilities:
         asset.ls: {}
         asset.cat: {}
         asset.stat: {}
   ```

3. Add this to `policies.cedar`. It lets `alice` read files through the agent `starter`.

   ```cedar
   @id("starter-asset")
   permit(principal == Dekopon::Principal::"alice",
          action in [Dekopon::Action::"asset.ls",
                     Dekopon::Action::"asset.cat",
                     Dekopon::Action::"asset.stat"],
          resource == Dekopon::Provider::"asset")
   when { context has via && context.via == "dekopon-gatewayd"
        && context has agent && context.agent == "starter" };
   ```

4. In `catalog.yaml`, change “You can run one command:” to “You can run” in `instructions`.
   Replace the last sentence with “For chat files, start with `asset --help`.”

5. Run `dekopon-brokerd check broker.yaml`. Start the broker and gateway as the
   starter shows, then ask.

   ```sh
   echo 'The boiler was serviced in May.' > note.txt
   dekopon-gatewayd fauxlack post --from alice --in dalice --file note.txt 'What does this file say?'
   ```

For a long-running broker, [install](https://dekopon-agents.github.io/providers/ship/#install)
`ghcr.io/dekopon-agents/provider-asset` by digest instead. Use
`providerSet: {lockPath: providers.lock.yaml, storePath: store}` in place of the `providers:` list.

## Let it do more

Each of these needs its line beside `asset.stat: {}` and its action in the policy's list.

| To | Line in `broker.yaml` | Action |
|---|---|---|
| Save piped text as a file | `asset.attach: {constraints: {asset: {attach: true}}}` | `Dekopon::Action::"asset.attach"` |
| Remove a file that wasn't sent | `asset.rm: {constraints: {asset: {remove: true}}}` | `Dekopon::Action::"asset.rm"` |
| Send a file to the chat | `asset.send: {constraints: {asset: {send: true}}}` | `Dekopon::Action::"asset.send"` |

Saving also needs this at the top level of `broker.yaml`. Give `rootPath` a directory of its own, because
**the broker empties it every time it starts**.

```yaml
assets: {rootPath: broker-assets, maxInFlightBytes: 8388608}
```

Saving never sends. Other plugins that make files rely on `asset.send` to deliver them.

## What it leaves open

- What a file says is a stranger's word, and can steer the agent that reads it.
- `queued` means the file goes out with the agent's next message, which can be one before its answer. The
  chat service can still refuse the file or rename it.
- The type given to a saved file is only a label. Nothing checks that the content matches.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you choose.

Report a security hole
[privately, in the main repository](https://github.com/dekopon-agents/dekopon/security/advisories/new),
not in a public issue.
