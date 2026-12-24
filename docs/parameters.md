# Parameters

Every value of a patch is a parameter. Values are kept as the D-50 shows them, so a byte of a D-50 SysEx block is the value less its minimum; the last column is that byte's offset in its block (see [the importer](overview.md#importing-d-50-patches)). The ids are permanent: a saved state and an automation lane name the parameters by them.

This file is made from the engine's table (`crates/la-core/src/params.rs`) by `LA_BLESS=1 cargo test`, and a test checks it is up to date.

## Patch

| Id | Parameter | Values | Default | D-50 byte |
| --- | --- | --- | --- | --- |
| 1 | Key Mode | Whole, Dual, Split, Separate, Whole Solo, Dual Solo, Split Upper Solo, Split Lower Solo, Separate Solo | Whole | 0x12 |
| 2 | Split Point | C2 … C7 (61) | C4 | 0x13 |
| 3 | Portamento Mode | Upper, Lower, Upper & Lower | Upper & Lower | 0x14 |
| 4 | Hold Mode | Upper, Lower, Upper & Lower | Upper & Lower | 0x15 |
| 5 | Upper Key Shift | -24 to 24 | 0 | 0x16 |
| 6 | Lower Key Shift | -24 to 24 | 0 | 0x17 |
| 7 | Upper Fine Tune | -50 to 50 | 0 | 0x18 |
| 8 | Lower Fine Tune | -50 to 50 | 0 | 0x19 |
| 9 | Bender Range | 0 to 12 | 2 | 0x1A |
| 10 | Aftertouch Bend | -12 to 12 | 0 | 0x1B |
| 11 | Portamento Time | 0 to 100 | 0 | 0x1C |
| 12 | Reverb Type | Small Hall … User 32 (32) | Medium Hall | 0x1E |
| 13 | Reverb Balance | 0 to 100 | 25 | 0x1F |
| 14 | Total Volume | 0 to 100 | 80 | 0x20 |
| 15 | Tone Balance | 0 to 100 | 50 | 0x21 |
| 16 | Chase Mode | U-L, U-L-L, U-L-U | U-L | 0x22 |
| 17 | Chase Level | 0 to 100 | 50 | 0x23 |
| 18 | Chase Time | 0 to 100 | 30 | 0x24 |
| 19 | Chase | Off, On | Off | 0x28 |
| 20 | Portamento | Off, On | Off | 0x29 |
| 21 | Level | -48 to 12 dB | 0 | — |
| 22 | Polyphony | 1 to 32 | 32 | — |
| 23 | 32 kHz Character | Off, On | Off | — |

## Upper tone (common block)

| Id | Parameter | Values | Default | D-50 byte |
| --- | --- | --- | --- | --- |
| 101 | Upper Structure | 1: S+S, 2: S+S Ring, 3: P+S, 4: P+S Ring, 5: S+P Ring, 6: P+P, 7: P+P Ring | 1: S+S | 0x0A |
| 102 | Upper P-ENV Velocity | 0 to 2 | 0 | 0x0B |
| 103 | Upper P-ENV Time Keyfollow | 0 to 4 | 0 | 0x0C |
| 104 | Upper P-ENV T1 | 0 to 50 | 0 | 0x0D |
| 105 | Upper P-ENV T2 | 0 to 50 | 0 | 0x0E |
| 106 | Upper P-ENV T3 | 0 to 50 | 0 | 0x0F |
| 107 | Upper P-ENV T4 | 0 to 50 | 0 | 0x10 |
| 108 | Upper P-ENV L0 | -50 to 50 | 0 | 0x11 |
| 109 | Upper P-ENV L1 | -50 to 50 | 0 | 0x12 |
| 110 | Upper P-ENV L2 | -50 to 50 | 0 | 0x13 |
| 111 | Upper P-ENV Sustain | -50 to 50 | 0 | 0x14 |
| 112 | Upper P-ENV End | -50 to 50 | 0 | 0x15 |
| 113 | Upper Pitch LFO Depth | 0 to 100 | 0 | 0x16 |
| 114 | Upper Pitch Lever Depth | 0 to 100 | 30 | 0x17 |
| 115 | Upper Pitch Aftertouch Depth | 0 to 100 | 0 | 0x18 |
| 116 | Upper LFO1 Waveform | Triangle, Sawtooth, Square, Random | Triangle | 0x19 |
| 117 | Upper LFO1 Rate | 0 to 100 | 50 | 0x1A |
| 118 | Upper LFO1 Delay | 0 to 100 | 0 | 0x1B |
| 119 | Upper LFO1 Sync | Off, On, Key | Off | 0x1C |
| 120 | Upper LFO2 Waveform | Triangle, Sawtooth, Square, Random | Triangle | 0x1D |
| 121 | Upper LFO2 Rate | 0 to 100 | 30 | 0x1E |
| 122 | Upper LFO2 Delay | 0 to 100 | 0 | 0x1F |
| 123 | Upper LFO2 Sync | Off, On | Off | 0x20 |
| 124 | Upper LFO3 Waveform | Triangle, Sawtooth, Square, Random | Triangle | 0x21 |
| 125 | Upper LFO3 Rate | 0 to 100 | 70 | 0x22 |
| 126 | Upper LFO3 Delay | 0 to 100 | 0 | 0x23 |
| 127 | Upper LFO3 Sync | Off, On | Off | 0x24 |
| 128 | Upper Low EQ Frequency | 63 … 840 (16) | 125 | 0x25 |
| 129 | Upper Low EQ Gain | -12 to 12 | 0 | 0x26 |
| 130 | Upper High EQ Frequency | 250 … 9.5k (22) | 2.8k | 0x27 |
| 131 | Upper High EQ Q | 0.3, 0.5, 0.7, 1.0, 1.4, 2.0, 3.0, 4.2, 6.0 | 1.0 | 0x28 |
| 132 | Upper High EQ Gain | -12 to 12 | 0 | 0x29 |
| 133 | Upper Chorus Type | Chorus 1, Chorus 2, Flanger 1, Flanger 2, Feedback Chorus, Tremolo, Chorus Tremolo, Dimension | Chorus 1 | 0x2A |
| 134 | Upper Chorus Rate | 0 to 100 | 30 | 0x2B |
| 135 | Upper Chorus Depth | 0 to 100 | 50 | 0x2C |
| 136 | Upper Chorus Balance | 0 to 100 | 50 | 0x2D |
| 137 | Upper Partial Mute | Both Off, P1, P2, P1 & P2 | P1 & P2 | 0x2E |
| 138 | Upper Partial Balance | 0 to 100 | 50 | 0x2F |

## Upper P1 partial (partial block)

| Id | Parameter | Values | Default | D-50 byte |
| --- | --- | --- | --- | --- |
| 301 | Upper P1 WG Pitch Coarse | C1 … C7 (73) | C4 | 0x00 |
| 302 | Upper P1 WG Pitch Fine | -50 to 50 | 0 | 0x01 |
| 303 | Upper P1 WG Pitch Keyfollow | -1 … s2 (17) | 1 | 0x02 |
| 304 | Upper P1 WG LFO Mode | Off, +, -, A&L | + | 0x03 |
| 305 | Upper P1 WG P-ENV Mode | Off, +, - | + | 0x04 |
| 306 | Upper P1 WG Bender Mode | Off, Keyfollow, Normal | Normal | 0x05 |
| 307 | Upper P1 WG Waveform | Square, Sawtooth | Sawtooth | 0x06 |
| 308 | Upper P1 WG PCM Wave | 1 to 128 | 1 | 0x07 |
| 309 | Upper P1 WG Pulse Width | 0 to 100 | 0 | 0x08 |
| 310 | Upper P1 WG PW Velocity | -7 to 7 | 0 | 0x09 |
| 311 | Upper P1 WG PW LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x0A |
| 312 | Upper P1 WG PW LFO Depth | 0 to 100 | 0 | 0x0B |
| 313 | Upper P1 WG PW Aftertouch | -7 to 7 | 0 | 0x0C |
| 314 | Upper P1 TVF Cutoff | 0 to 100 | 55 | 0x0D |
| 315 | Upper P1 TVF Resonance | 0 to 30 | 6 | 0x0E |
| 316 | Upper P1 TVF Keyfollow | -1 … 2 (15) | 1/2 | 0x0F |
| 317 | Upper P1 TVF Bias Point | <A1 … >C7 (128) | >A1 | 0x10 |
| 318 | Upper P1 TVF Bias Level | -7 to 7 | 0 | 0x11 |
| 319 | Upper P1 TVF ENV Depth | 0 to 100 | 40 | 0x12 |
| 320 | Upper P1 TVF ENV Velocity | 0 to 100 | 30 | 0x13 |
| 321 | Upper P1 TVF ENV Depth Keyfollow | 0 to 4 | 0 | 0x14 |
| 322 | Upper P1 TVF ENV Time Keyfollow | 0 to 4 | 0 | 0x15 |
| 323 | Upper P1 TVF ENV T1 | 0 to 100 | 0 | 0x16 |
| 324 | Upper P1 TVF ENV T2 | 0 to 100 | 35 | 0x17 |
| 325 | Upper P1 TVF ENV T3 | 0 to 100 | 45 | 0x18 |
| 326 | Upper P1 TVF ENV T4 | 0 to 100 | 55 | 0x19 |
| 327 | Upper P1 TVF ENV T5 | 0 to 100 | 45 | 0x1A |
| 328 | Upper P1 TVF ENV L1 | 0 to 100 | 100 | 0x1B |
| 329 | Upper P1 TVF ENV L2 | 0 to 100 | 70 | 0x1C |
| 330 | Upper P1 TVF ENV L3 | 0 to 100 | 55 | 0x1D |
| 331 | Upper P1 TVF ENV Sustain | 0 to 100 | 45 | 0x1E |
| 332 | Upper P1 TVF ENV End | 0, 100 | 0 | 0x1F |
| 333 | Upper P1 TVF LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x20 |
| 334 | Upper P1 TVF LFO Depth | 0 to 100 | 0 | 0x21 |
| 335 | Upper P1 TVF Aftertouch | -7 to 7 | 0 | 0x22 |
| 336 | Upper P1 TVA Level | 0 to 100 | 80 | 0x23 |
| 337 | Upper P1 TVA Velocity | -50 to 50 | 25 | 0x24 |
| 338 | Upper P1 TVA Bias Point | <A1 … >C7 (128) | >A1 | 0x25 |
| 339 | Upper P1 TVA Bias Level | -12 to 0 | 0 | 0x26 |
| 340 | Upper P1 TVA ENV T1 | 0 to 100 | 0 | 0x27 |
| 341 | Upper P1 TVA ENV T2 | 0 to 100 | 30 | 0x28 |
| 342 | Upper P1 TVA ENV T3 | 0 to 100 | 40 | 0x29 |
| 343 | Upper P1 TVA ENV T4 | 0 to 100 | 50 | 0x2A |
| 344 | Upper P1 TVA ENV T5 | 0 to 100 | 40 | 0x2B |
| 345 | Upper P1 TVA ENV L1 | 0 to 100 | 100 | 0x2C |
| 346 | Upper P1 TVA ENV L2 | 0 to 100 | 90 | 0x2D |
| 347 | Upper P1 TVA ENV L3 | 0 to 100 | 85 | 0x2E |
| 348 | Upper P1 TVA ENV Sustain | 0 to 100 | 80 | 0x2F |
| 349 | Upper P1 TVA ENV End | 0, 100 | 0 | 0x30 |
| 350 | Upper P1 TVA ENV Velocity Follow | 0 to 4 | 0 | 0x31 |
| 351 | Upper P1 TVA ENV Time Keyfollow | 0 to 4 | 0 | 0x32 |
| 352 | Upper P1 TVA LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x33 |
| 353 | Upper P1 TVA LFO Depth | 0 to 100 | 0 | 0x34 |
| 354 | Upper P1 TVA Aftertouch | -7 to 7 | 0 | 0x35 |

## Upper P2 partial (partial block)

| Id | Parameter | Values | Default | D-50 byte |
| --- | --- | --- | --- | --- |
| 401 | Upper P2 WG Pitch Coarse | C1 … C7 (73) | C4 | 0x00 |
| 402 | Upper P2 WG Pitch Fine | -50 to 50 | 0 | 0x01 |
| 403 | Upper P2 WG Pitch Keyfollow | -1 … s2 (17) | 1 | 0x02 |
| 404 | Upper P2 WG LFO Mode | Off, +, -, A&L | + | 0x03 |
| 405 | Upper P2 WG P-ENV Mode | Off, +, - | + | 0x04 |
| 406 | Upper P2 WG Bender Mode | Off, Keyfollow, Normal | Normal | 0x05 |
| 407 | Upper P2 WG Waveform | Square, Sawtooth | Sawtooth | 0x06 |
| 408 | Upper P2 WG PCM Wave | 1 to 128 | 1 | 0x07 |
| 409 | Upper P2 WG Pulse Width | 0 to 100 | 0 | 0x08 |
| 410 | Upper P2 WG PW Velocity | -7 to 7 | 0 | 0x09 |
| 411 | Upper P2 WG PW LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x0A |
| 412 | Upper P2 WG PW LFO Depth | 0 to 100 | 0 | 0x0B |
| 413 | Upper P2 WG PW Aftertouch | -7 to 7 | 0 | 0x0C |
| 414 | Upper P2 TVF Cutoff | 0 to 100 | 55 | 0x0D |
| 415 | Upper P2 TVF Resonance | 0 to 30 | 6 | 0x0E |
| 416 | Upper P2 TVF Keyfollow | -1 … 2 (15) | 1/2 | 0x0F |
| 417 | Upper P2 TVF Bias Point | <A1 … >C7 (128) | >A1 | 0x10 |
| 418 | Upper P2 TVF Bias Level | -7 to 7 | 0 | 0x11 |
| 419 | Upper P2 TVF ENV Depth | 0 to 100 | 40 | 0x12 |
| 420 | Upper P2 TVF ENV Velocity | 0 to 100 | 30 | 0x13 |
| 421 | Upper P2 TVF ENV Depth Keyfollow | 0 to 4 | 0 | 0x14 |
| 422 | Upper P2 TVF ENV Time Keyfollow | 0 to 4 | 0 | 0x15 |
| 423 | Upper P2 TVF ENV T1 | 0 to 100 | 0 | 0x16 |
| 424 | Upper P2 TVF ENV T2 | 0 to 100 | 35 | 0x17 |
| 425 | Upper P2 TVF ENV T3 | 0 to 100 | 45 | 0x18 |
| 426 | Upper P2 TVF ENV T4 | 0 to 100 | 55 | 0x19 |
| 427 | Upper P2 TVF ENV T5 | 0 to 100 | 45 | 0x1A |
| 428 | Upper P2 TVF ENV L1 | 0 to 100 | 100 | 0x1B |
| 429 | Upper P2 TVF ENV L2 | 0 to 100 | 70 | 0x1C |
| 430 | Upper P2 TVF ENV L3 | 0 to 100 | 55 | 0x1D |
| 431 | Upper P2 TVF ENV Sustain | 0 to 100 | 45 | 0x1E |
| 432 | Upper P2 TVF ENV End | 0, 100 | 0 | 0x1F |
| 433 | Upper P2 TVF LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x20 |
| 434 | Upper P2 TVF LFO Depth | 0 to 100 | 0 | 0x21 |
| 435 | Upper P2 TVF Aftertouch | -7 to 7 | 0 | 0x22 |
| 436 | Upper P2 TVA Level | 0 to 100 | 80 | 0x23 |
| 437 | Upper P2 TVA Velocity | -50 to 50 | 25 | 0x24 |
| 438 | Upper P2 TVA Bias Point | <A1 … >C7 (128) | >A1 | 0x25 |
| 439 | Upper P2 TVA Bias Level | -12 to 0 | 0 | 0x26 |
| 440 | Upper P2 TVA ENV T1 | 0 to 100 | 0 | 0x27 |
| 441 | Upper P2 TVA ENV T2 | 0 to 100 | 30 | 0x28 |
| 442 | Upper P2 TVA ENV T3 | 0 to 100 | 40 | 0x29 |
| 443 | Upper P2 TVA ENV T4 | 0 to 100 | 50 | 0x2A |
| 444 | Upper P2 TVA ENV T5 | 0 to 100 | 40 | 0x2B |
| 445 | Upper P2 TVA ENV L1 | 0 to 100 | 100 | 0x2C |
| 446 | Upper P2 TVA ENV L2 | 0 to 100 | 90 | 0x2D |
| 447 | Upper P2 TVA ENV L3 | 0 to 100 | 85 | 0x2E |
| 448 | Upper P2 TVA ENV Sustain | 0 to 100 | 80 | 0x2F |
| 449 | Upper P2 TVA ENV End | 0, 100 | 0 | 0x30 |
| 450 | Upper P2 TVA ENV Velocity Follow | 0 to 4 | 0 | 0x31 |
| 451 | Upper P2 TVA ENV Time Keyfollow | 0 to 4 | 0 | 0x32 |
| 452 | Upper P2 TVA LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x33 |
| 453 | Upper P2 TVA LFO Depth | 0 to 100 | 0 | 0x34 |
| 454 | Upper P2 TVA Aftertouch | -7 to 7 | 0 | 0x35 |

## Lower tone (common block)

| Id | Parameter | Values | Default | D-50 byte |
| --- | --- | --- | --- | --- |
| 201 | Lower Structure | 1: S+S, 2: S+S Ring, 3: P+S, 4: P+S Ring, 5: S+P Ring, 6: P+P, 7: P+P Ring | 1: S+S | 0x0A |
| 202 | Lower P-ENV Velocity | 0 to 2 | 0 | 0x0B |
| 203 | Lower P-ENV Time Keyfollow | 0 to 4 | 0 | 0x0C |
| 204 | Lower P-ENV T1 | 0 to 50 | 0 | 0x0D |
| 205 | Lower P-ENV T2 | 0 to 50 | 0 | 0x0E |
| 206 | Lower P-ENV T3 | 0 to 50 | 0 | 0x0F |
| 207 | Lower P-ENV T4 | 0 to 50 | 0 | 0x10 |
| 208 | Lower P-ENV L0 | -50 to 50 | 0 | 0x11 |
| 209 | Lower P-ENV L1 | -50 to 50 | 0 | 0x12 |
| 210 | Lower P-ENV L2 | -50 to 50 | 0 | 0x13 |
| 211 | Lower P-ENV Sustain | -50 to 50 | 0 | 0x14 |
| 212 | Lower P-ENV End | -50 to 50 | 0 | 0x15 |
| 213 | Lower Pitch LFO Depth | 0 to 100 | 0 | 0x16 |
| 214 | Lower Pitch Lever Depth | 0 to 100 | 30 | 0x17 |
| 215 | Lower Pitch Aftertouch Depth | 0 to 100 | 0 | 0x18 |
| 216 | Lower LFO1 Waveform | Triangle, Sawtooth, Square, Random | Triangle | 0x19 |
| 217 | Lower LFO1 Rate | 0 to 100 | 50 | 0x1A |
| 218 | Lower LFO1 Delay | 0 to 100 | 0 | 0x1B |
| 219 | Lower LFO1 Sync | Off, On, Key | Off | 0x1C |
| 220 | Lower LFO2 Waveform | Triangle, Sawtooth, Square, Random | Triangle | 0x1D |
| 221 | Lower LFO2 Rate | 0 to 100 | 30 | 0x1E |
| 222 | Lower LFO2 Delay | 0 to 100 | 0 | 0x1F |
| 223 | Lower LFO2 Sync | Off, On | Off | 0x20 |
| 224 | Lower LFO3 Waveform | Triangle, Sawtooth, Square, Random | Triangle | 0x21 |
| 225 | Lower LFO3 Rate | 0 to 100 | 70 | 0x22 |
| 226 | Lower LFO3 Delay | 0 to 100 | 0 | 0x23 |
| 227 | Lower LFO3 Sync | Off, On | Off | 0x24 |
| 228 | Lower Low EQ Frequency | 63 … 840 (16) | 125 | 0x25 |
| 229 | Lower Low EQ Gain | -12 to 12 | 0 | 0x26 |
| 230 | Lower High EQ Frequency | 250 … 9.5k (22) | 2.8k | 0x27 |
| 231 | Lower High EQ Q | 0.3, 0.5, 0.7, 1.0, 1.4, 2.0, 3.0, 4.2, 6.0 | 1.0 | 0x28 |
| 232 | Lower High EQ Gain | -12 to 12 | 0 | 0x29 |
| 233 | Lower Chorus Type | Chorus 1, Chorus 2, Flanger 1, Flanger 2, Feedback Chorus, Tremolo, Chorus Tremolo, Dimension | Chorus 1 | 0x2A |
| 234 | Lower Chorus Rate | 0 to 100 | 30 | 0x2B |
| 235 | Lower Chorus Depth | 0 to 100 | 50 | 0x2C |
| 236 | Lower Chorus Balance | 0 to 100 | 50 | 0x2D |
| 237 | Lower Partial Mute | Both Off, P1, P2, P1 & P2 | P1 & P2 | 0x2E |
| 238 | Lower Partial Balance | 0 to 100 | 50 | 0x2F |

## Lower P1 partial (partial block)

| Id | Parameter | Values | Default | D-50 byte |
| --- | --- | --- | --- | --- |
| 501 | Lower P1 WG Pitch Coarse | C1 … C7 (73) | C4 | 0x00 |
| 502 | Lower P1 WG Pitch Fine | -50 to 50 | 0 | 0x01 |
| 503 | Lower P1 WG Pitch Keyfollow | -1 … s2 (17) | 1 | 0x02 |
| 504 | Lower P1 WG LFO Mode | Off, +, -, A&L | + | 0x03 |
| 505 | Lower P1 WG P-ENV Mode | Off, +, - | + | 0x04 |
| 506 | Lower P1 WG Bender Mode | Off, Keyfollow, Normal | Normal | 0x05 |
| 507 | Lower P1 WG Waveform | Square, Sawtooth | Sawtooth | 0x06 |
| 508 | Lower P1 WG PCM Wave | 1 to 128 | 1 | 0x07 |
| 509 | Lower P1 WG Pulse Width | 0 to 100 | 0 | 0x08 |
| 510 | Lower P1 WG PW Velocity | -7 to 7 | 0 | 0x09 |
| 511 | Lower P1 WG PW LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x0A |
| 512 | Lower P1 WG PW LFO Depth | 0 to 100 | 0 | 0x0B |
| 513 | Lower P1 WG PW Aftertouch | -7 to 7 | 0 | 0x0C |
| 514 | Lower P1 TVF Cutoff | 0 to 100 | 55 | 0x0D |
| 515 | Lower P1 TVF Resonance | 0 to 30 | 6 | 0x0E |
| 516 | Lower P1 TVF Keyfollow | -1 … 2 (15) | 1/2 | 0x0F |
| 517 | Lower P1 TVF Bias Point | <A1 … >C7 (128) | >A1 | 0x10 |
| 518 | Lower P1 TVF Bias Level | -7 to 7 | 0 | 0x11 |
| 519 | Lower P1 TVF ENV Depth | 0 to 100 | 40 | 0x12 |
| 520 | Lower P1 TVF ENV Velocity | 0 to 100 | 30 | 0x13 |
| 521 | Lower P1 TVF ENV Depth Keyfollow | 0 to 4 | 0 | 0x14 |
| 522 | Lower P1 TVF ENV Time Keyfollow | 0 to 4 | 0 | 0x15 |
| 523 | Lower P1 TVF ENV T1 | 0 to 100 | 0 | 0x16 |
| 524 | Lower P1 TVF ENV T2 | 0 to 100 | 35 | 0x17 |
| 525 | Lower P1 TVF ENV T3 | 0 to 100 | 45 | 0x18 |
| 526 | Lower P1 TVF ENV T4 | 0 to 100 | 55 | 0x19 |
| 527 | Lower P1 TVF ENV T5 | 0 to 100 | 45 | 0x1A |
| 528 | Lower P1 TVF ENV L1 | 0 to 100 | 100 | 0x1B |
| 529 | Lower P1 TVF ENV L2 | 0 to 100 | 70 | 0x1C |
| 530 | Lower P1 TVF ENV L3 | 0 to 100 | 55 | 0x1D |
| 531 | Lower P1 TVF ENV Sustain | 0 to 100 | 45 | 0x1E |
| 532 | Lower P1 TVF ENV End | 0, 100 | 0 | 0x1F |
| 533 | Lower P1 TVF LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x20 |
| 534 | Lower P1 TVF LFO Depth | 0 to 100 | 0 | 0x21 |
| 535 | Lower P1 TVF Aftertouch | -7 to 7 | 0 | 0x22 |
| 536 | Lower P1 TVA Level | 0 to 100 | 80 | 0x23 |
| 537 | Lower P1 TVA Velocity | -50 to 50 | 25 | 0x24 |
| 538 | Lower P1 TVA Bias Point | <A1 … >C7 (128) | >A1 | 0x25 |
| 539 | Lower P1 TVA Bias Level | -12 to 0 | 0 | 0x26 |
| 540 | Lower P1 TVA ENV T1 | 0 to 100 | 0 | 0x27 |
| 541 | Lower P1 TVA ENV T2 | 0 to 100 | 30 | 0x28 |
| 542 | Lower P1 TVA ENV T3 | 0 to 100 | 40 | 0x29 |
| 543 | Lower P1 TVA ENV T4 | 0 to 100 | 50 | 0x2A |
| 544 | Lower P1 TVA ENV T5 | 0 to 100 | 40 | 0x2B |
| 545 | Lower P1 TVA ENV L1 | 0 to 100 | 100 | 0x2C |
| 546 | Lower P1 TVA ENV L2 | 0 to 100 | 90 | 0x2D |
| 547 | Lower P1 TVA ENV L3 | 0 to 100 | 85 | 0x2E |
| 548 | Lower P1 TVA ENV Sustain | 0 to 100 | 80 | 0x2F |
| 549 | Lower P1 TVA ENV End | 0, 100 | 0 | 0x30 |
| 550 | Lower P1 TVA ENV Velocity Follow | 0 to 4 | 0 | 0x31 |
| 551 | Lower P1 TVA ENV Time Keyfollow | 0 to 4 | 0 | 0x32 |
| 552 | Lower P1 TVA LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x33 |
| 553 | Lower P1 TVA LFO Depth | 0 to 100 | 0 | 0x34 |
| 554 | Lower P1 TVA Aftertouch | -7 to 7 | 0 | 0x35 |

## Lower P2 partial (partial block)

| Id | Parameter | Values | Default | D-50 byte |
| --- | --- | --- | --- | --- |
| 601 | Lower P2 WG Pitch Coarse | C1 … C7 (73) | C4 | 0x00 |
| 602 | Lower P2 WG Pitch Fine | -50 to 50 | 0 | 0x01 |
| 603 | Lower P2 WG Pitch Keyfollow | -1 … s2 (17) | 1 | 0x02 |
| 604 | Lower P2 WG LFO Mode | Off, +, -, A&L | + | 0x03 |
| 605 | Lower P2 WG P-ENV Mode | Off, +, - | + | 0x04 |
| 606 | Lower P2 WG Bender Mode | Off, Keyfollow, Normal | Normal | 0x05 |
| 607 | Lower P2 WG Waveform | Square, Sawtooth | Sawtooth | 0x06 |
| 608 | Lower P2 WG PCM Wave | 1 to 128 | 1 | 0x07 |
| 609 | Lower P2 WG Pulse Width | 0 to 100 | 0 | 0x08 |
| 610 | Lower P2 WG PW Velocity | -7 to 7 | 0 | 0x09 |
| 611 | Lower P2 WG PW LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x0A |
| 612 | Lower P2 WG PW LFO Depth | 0 to 100 | 0 | 0x0B |
| 613 | Lower P2 WG PW Aftertouch | -7 to 7 | 0 | 0x0C |
| 614 | Lower P2 TVF Cutoff | 0 to 100 | 55 | 0x0D |
| 615 | Lower P2 TVF Resonance | 0 to 30 | 6 | 0x0E |
| 616 | Lower P2 TVF Keyfollow | -1 … 2 (15) | 1/2 | 0x0F |
| 617 | Lower P2 TVF Bias Point | <A1 … >C7 (128) | >A1 | 0x10 |
| 618 | Lower P2 TVF Bias Level | -7 to 7 | 0 | 0x11 |
| 619 | Lower P2 TVF ENV Depth | 0 to 100 | 40 | 0x12 |
| 620 | Lower P2 TVF ENV Velocity | 0 to 100 | 30 | 0x13 |
| 621 | Lower P2 TVF ENV Depth Keyfollow | 0 to 4 | 0 | 0x14 |
| 622 | Lower P2 TVF ENV Time Keyfollow | 0 to 4 | 0 | 0x15 |
| 623 | Lower P2 TVF ENV T1 | 0 to 100 | 0 | 0x16 |
| 624 | Lower P2 TVF ENV T2 | 0 to 100 | 35 | 0x17 |
| 625 | Lower P2 TVF ENV T3 | 0 to 100 | 45 | 0x18 |
| 626 | Lower P2 TVF ENV T4 | 0 to 100 | 55 | 0x19 |
| 627 | Lower P2 TVF ENV T5 | 0 to 100 | 45 | 0x1A |
| 628 | Lower P2 TVF ENV L1 | 0 to 100 | 100 | 0x1B |
| 629 | Lower P2 TVF ENV L2 | 0 to 100 | 70 | 0x1C |
| 630 | Lower P2 TVF ENV L3 | 0 to 100 | 55 | 0x1D |
| 631 | Lower P2 TVF ENV Sustain | 0 to 100 | 45 | 0x1E |
| 632 | Lower P2 TVF ENV End | 0, 100 | 0 | 0x1F |
| 633 | Lower P2 TVF LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x20 |
| 634 | Lower P2 TVF LFO Depth | 0 to 100 | 0 | 0x21 |
| 635 | Lower P2 TVF Aftertouch | -7 to 7 | 0 | 0x22 |
| 636 | Lower P2 TVA Level | 0 to 100 | 80 | 0x23 |
| 637 | Lower P2 TVA Velocity | -50 to 50 | 25 | 0x24 |
| 638 | Lower P2 TVA Bias Point | <A1 … >C7 (128) | >A1 | 0x25 |
| 639 | Lower P2 TVA Bias Level | -12 to 0 | 0 | 0x26 |
| 640 | Lower P2 TVA ENV T1 | 0 to 100 | 0 | 0x27 |
| 641 | Lower P2 TVA ENV T2 | 0 to 100 | 30 | 0x28 |
| 642 | Lower P2 TVA ENV T3 | 0 to 100 | 40 | 0x29 |
| 643 | Lower P2 TVA ENV T4 | 0 to 100 | 50 | 0x2A |
| 644 | Lower P2 TVA ENV T5 | 0 to 100 | 40 | 0x2B |
| 645 | Lower P2 TVA ENV L1 | 0 to 100 | 100 | 0x2C |
| 646 | Lower P2 TVA ENV L2 | 0 to 100 | 90 | 0x2D |
| 647 | Lower P2 TVA ENV L3 | 0 to 100 | 85 | 0x2E |
| 648 | Lower P2 TVA ENV Sustain | 0 to 100 | 80 | 0x2F |
| 649 | Lower P2 TVA ENV End | 0, 100 | 0 | 0x30 |
| 650 | Lower P2 TVA ENV Velocity Follow | 0 to 4 | 0 | 0x31 |
| 651 | Lower P2 TVA ENV Time Keyfollow | 0 to 4 | 0 | 0x32 |
| 652 | Lower P2 TVA LFO Select | +1, -1, +2, -2, +3, -3 | +1 | 0x33 |
| 653 | Lower P2 TVA LFO Depth | 0 to 100 | 0 | 0x34 |
| 654 | Lower P2 TVA Aftertouch | -7 to 7 | 0 | 0x35 |
