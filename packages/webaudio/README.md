# `cinch/webaudio`

Type-safe Web Audio API graph bindings, sample-accurate Wasm DSP streaming (`AudioWorkletNode`), and pure Cinch oscillator/synth primitives for `wasm32-unknown-unknown`.

## Modules

- `WebAudio` — top-level facade re-exporting all submodules.
- `WebAudio.Types` — algebraic types for `Waveform`, `FilterKind`, and `AudioNodeId`.
- `WebAudio.Raw` — `foreign import ccall "cinch_audio_*"` Wasm host imports.
- `WebAudio.Synth` — Web Audio node graph builders, polyphonic note/percussion triggers, bounds-checked `Bytes` float32 helpers (`audio-read-f32`, `audio-write-f32`), zero-copy PCM block submission (`audio-submit-pcm-bytes`), analyser scope readout (`audio-read-scope-bytes`), and pure Cinch DSP primitives (`midi-to-hz`, `osc-sine`, `osc-saw`, `osc-tri`, `soft-clip`).

## JavaScript host bridge

Import [`js/cinch-webaudio-bridge.mjs`](js/cinch-webaudio-bridge.mjs), instantiate the Wasm module with `audioHost.getImports(() => memory)`, and call `await audioHost.enable()` inside a user gesture handler to unlock `AudioContext` and start the inline `AudioWorkletNode` PCM ring sink.
