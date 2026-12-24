# Oscairn LA (`org.oscairn.la`)

A Linear Arithmetic (LA) synthesizer CLAP instrument for the [Oscairn](https://oscairn.org) synth platform: synth and
PCM partials in the seven structures of Roland's D-50, with ring modulation, chorus, reverb and chase.

- **Plugin ID**: `org.oscairn.la`
- **Built-in PCM bank**: `Oscairn`, 24 attacks and loops made from formulas: no recording and no manufacturer ROM ships.
- **Other PCM banks**: installed as RFC 0052 items (`Items/org.oscairn.la.model/`) of `.owf`/`.osp` waves
  ([docs/models.md](docs/models.md)).
- **D-50 patches**: `la-syx` reads `.syx` dumps into saved states ([docs/overview.md](docs/overview.md#importing-d-50-patches)).
- **What it plays and how**: [docs/overview.md](docs/overview.md); every parameter: [docs/parameters.md](docs/parameters.md).
- **Design & roadmap**: [oscairn/oscairn#591](https://github.com/oscairn/oscairn/issues/591).

## Building

```sh
cargo test --workspace
cargo build --release -p oscairn-la   # target/release/liboscairn_la.{so,dylib} or oscairn_la.dll: rename to oscairn-la.clap
python3 tools/release/init_library.py oscairn-la.clap oscairn-la-init.olib
```

- `crates/la-core`: the engine, `no_std`, allocating nothing while it plays; its parameter table, built-in bank and
  `.syx` reader.
- `crates/la-clap`: the CLAP plugin, on the Oscairn plugin SDK, and the `la-syx` tool.
- `Layouts/`, `Types/`: the plugin's screen and its PCM bank item type. The layout and `docs/parameters.md` are made
  from the parameter table: `LA_BLESS=1 cargo test` writes them, and the tests check they are current.

## License

GNU Affero General Public License v3.0 — see [LICENSE](LICENSE).
