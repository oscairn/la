# PCM banks

A PCM partial plays a wave of a **bank**, chosen by its WG PCM Wave number (1 to 128). The bank is a library item of
the type `org.oscairn.la.model`
([RFC 0052](https://github.com/oscairn/oscairn/blob/main/docs/rfcs/0052-models-as-library-items.md)), declared in
[`Types/org.oscairn.la/model.json`](../Types/org.oscairn.la/model.json). It installs as
`Items/org.oscairn.la.model/<name>.ola-model/model.json` and is chosen with the PCM Bank picker on the Patch page. The
built-in bank, **Oscairn**, is compiled in and needs no item.

No manufacturer's ROM ships with the plugin. A bank can hold waves recorded from hardware you own, or a clean-room
pack under a free license; its waves are `.owf` waveforms (key and velocity regions, root, tuning, loop) over `.osp`
sample packs, the formats Oscairn's Sampler uses.

```json
{
  "format": "org.oscairn.la.model",
  "version": 1,
  "info": { "id": "com.example.la.attacks", "name": "Attacks" },
  "waves": [
    { "name": "Mallet", "waveform": "mallet.owf" },
    { "name": "Breath", "waveform": "breath.owf", "level": 0.8 },
    { "name": "Strings Loop", "waveform": "0f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0" }
  ]
}
```

The values show the format; the files are no real bank's.

| Field | Range | What it is |
| --- | --- | --- |
| `info.id` | 1 to 64 bytes | The item's id, which a saved state names |
| `info.name` | text | What the picker shows |
| `waves` | 1 to 128 entries | The waves, in number order: the first is WG PCM Wave 1 |
| `waves[].name` | 1 to 32 bytes | The wave's name |
| `waves[].waveform` | 64-hex id or relative `.owf` path | Its waveform: by content id (found through the host, else as `<id>.owf` beside the document), or a file beside the document. Its samples are found through the host, else in `.osp` packs beside the document or in `samples/` |
| `waves[].level` | 0 to 4 | Its gain (default 1) |

A region of a waveform plays from its start; a region with a loop plays its loop until the TVA ends the note. The
region's root and tuning set its pitch, so the WG's pitch values move it as they move a synth partial.

A wave number past the end of the bank wraps round to its start, so a D-50 patch played with a smaller bank still
sounds, if not as it did. For an imported patch to sound as written, the bank's waves must be in the D-50's order.

An unknown field, a value out of range, a document over 64 KiB or samples over 256 MiB are refused, with the reason,
and the bank that was playing stays. A bank chosen while notes sound fades them out in a few milliseconds and comes in
after them. A saved state names
the item by id and content hash; if it is not installed, the built-in bank plays and the state goes on naming it.

## The built-in bank

Every wave of **Oscairn** is made from a formula when the plugin starts: none is a recording. The attacks are
one-shot; the loops repeat for as long as the note sounds.

| Number | Wave | Kind |
| --- | --- | --- |
| 1 | Marimba | Attack: struck bar, partials 1, 3.93, 9.2 and a mallet click |
| 2 | Vibes | Attack: struck bar, long |
| 3 | Bell | Attack: bell partials, hum to upper tierce |
| 4 | Glass | Attack: struck glass |
| 5 | Kalimba | Attack: plucked tine |
| 6 | Steel Drum | Attack |
| 7 | Hammer | Attack: felt hammer on a string |
| 8 | Tine | Attack: the bright strike of an electric piano |
| 9 | Breath | Attack: band of noise, rising |
| 10 | Chiff | Attack: a pipe's short chiff |
| 11 | Shaku | Attack: narrow breath, flute-like |
| 12 | Hiss | Attack: high noise burst |
| 13 | Pluck | Attack: plucked string |
| 14 | Harp | Attack: plucked string, long |
| 15 | Bow | Attack: bowed string, brightening, with rosin |
| 16 | Brass | Attack: brass blat |
| 17 | Organ | Loop: harmonics 1, 2, 3, 4, 6, 8 |
| 18 | Odd | Loop: odd harmonics |
| 19 | Formant | Loop: a vowel's formant |
| 20 | Hollow | Loop: octaves |
| 21 | Spectrum | Loop: high, sparse harmonics |
| 22 | Glass Loop | Loop: bell-like harmonics |
| 23 | Choir | Loop: a voice's harmonics |
| 24 | Noise Loop | Loop: white noise |

Wave numbers 25 to 128 wrap round to these.
