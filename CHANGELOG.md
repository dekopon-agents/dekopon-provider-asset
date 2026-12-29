# Changelog

## [Unreleased]

## [0.8.0] - 2026-12-29

- Show how to read conversation assets and opt in to attachment separately (#24)

## [0.7.0] - 2026-12-29

- Report decoded file sizes for base64 assets in `asset stat` (#23)

## [0.6.0] - 2026-12-27

- Release from main, without a pull request (#21)
- Support --name on asset send to request a delivery filename (#22)

## [0.5.0] - 2026-12-23

### Changed

- `asset ls` prints the gateway's list of every file in the chat, newest first, instead of JSON. The list needs a gateway on Dekopon 0.128.0 or newer; outside one it prints nothing.

## [0.4.0] - 2026-12-15

- `asset cat` writes the file's raw UTF-8 text to stdout, streamed, instead of a JSON envelope, and no longer refuses past 131072 bytes; pipe it to grep -n, sed -n or tail. Metadata moves to the new `asset stat`.

## [0.3.2] - 2026-12-11

- `asset cat` reads an uploaded SVG as inert source text.
- Bump serde and serde_json past RUSTSEC-2026-0649/0650/0659 and the yanked serde 1.0.229.

## [0.3.1] - 2026-12-06

- Update the SDK and test harness to Dekopon 0.106.0 and patched Wasmtime.

## [0.3.0] - 2026-10-25

- Take `chat-asset:N` references as written for `cat`, `send`, and `rm`; refuse bare numbers with a usage error. Keep `ls`, capabilities, schemas, WIT, and SDK pins unchanged.

## [0.2.1] - 2026-10-08

- Pin the asset provider SDK, testkit, broker host and carried Dekopon dependencies to 0.36.0; preserve the asset command and WIT contracts.

## [0.2.0] - 2026-10-03

- Migrate asset commands to the typed Dekopon 0.31.0 SDK and stdio streams.
- Keep broker-owned asset handles, bounded text and stdin attachment semantics; validate the real component and broker refusal.

## [0.1.0] - 2026-09-21

- First asset provider release on Dekopon SDK 0.18.0: `asset ls`, `rm`, `send`, `cat`, and `attach`.
- Pure command proposals preserve exact asset references for gateway descriptor discovery.
- Bounded UTF-8 text reads and stdin attachment through broker-owned handles; attach is not send.
- Native injected asset tests, real component proposal/refusal tests, and shared CI/release gates.
