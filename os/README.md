# One source, and what each system changes

Every Antarjāla is built from this repository: `core/` (the Rust core) and `shared/` (page scripts, words,
the block list) are the same everywhere; `src/` is the window on Linux, macOS and Windows, `android/` and
`ios/` are the phones' own.

`app.properties` holds what every build shares. The file named after a system holds what only that one
changes, so nothing is typed twice. Gradle, bash and Xcode all read `KEY = value`:

- No `//` in a value: Xcode takes it for a comment. Sites are written without `https://`.
- The version is also in `Cargo.toml` and `core/Cargo.toml`, which can't read a file; a core test holds them equal.
- A store build needs a build number higher than its last upload: raise it here.
