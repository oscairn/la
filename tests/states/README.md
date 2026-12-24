# Saved test states

Saved states of Oscairn LA (`org.oscairn.la`), one folder per published version, each written by that version's
`state.save`. `cargo test` opens every `.state` here through the plugin's CLAP entry points
(`the_saved_states_of_every_release_open_and_sound`): each must load, save the same bytes again and sound. The
`oscairn/packages` `state-check` job plays the same files with the published builds.

- `default.state`: a fresh instance.
- `pwm-squares-hall.state`: two squares at pulse width 80, one swept by LFO 1, through the Large Hall at full wet.
- `pcm-ring-flanger.state`: the Upper tone in structure 4 (P+S Ring) with Flanger 1, key mode Dual.

They are written by `write_the_states` in `crates/la-clap/tests/plugin.rs`, run on the release's own tag:

```sh
cargo test -p oscairn-la --test plugin write_the_states -- --ignored
```
