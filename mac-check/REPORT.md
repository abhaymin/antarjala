# Antarjāla on macOS: first build check (2026-12-06)

- Machine: Mac mini, Apple M4 (arm64), macOS 27.3 (26C5056a), Xcode 26.6 tools, cargo 1.100.0
- Commit built: ecf0d7b plus the two fixes below

## Build
`cargo build --release` failed first (see `build-first-attempt.log`) with two errors in `src/native.rs`, both in the macOS-only `compile_shield`:
1. `WKContentRuleListStore::defaultStore()` needs a `MainThreadMarker` in objc2-web-kit 0.3.2. Fix: get one with `objc2::MainThreadMarker::new()` and return early if not on the main thread.
2. The completion handler argument is `Option<&Block<..>>`. Fix: pass `Some(&done)`.

After that it builds (`build.log`). No other platform's code was touched.

## cargo test
14 passed, 1 failed (`test.log`). The failure is `address::tests::typed_text_goes_where_search_sends_it`: it expects `/etc/hostname` to become `file:///etc/hostname`, but that file does not exist on macOS, so the text goes to search. Not fixed here (the test is shared with Linux).

## Self-tests
- full: DONE 26 passed, 0 failed
- extensions: DONE 5 passed, 0 failed
- input: DONE 24 passed, 0 failed

Reports are `*-report.txt`, stdout is `*-out.txt`. stderr was empty for all three runs.

## Size
See `size.txt`: release binary 25,231,680 bytes, 6,215,012 bytes with `xz -9`.

Small profile (`cargo build --profile small`, 1m 58s here, log in `build-small.log`): see `size.txt`. The small binary also passes the three self-tests (`small-*-report.txt`, `small-*-out.txt`): full 26 passed, 0 failed; extensions 5 passed, 0 failed; input 24 passed, 0 failed. stderr was empty.

## Not done
- No screenshots: Screen Recording is not granted to the app this session runs in, and no full-screen capture was taken.
