import harmonicSource from '../data/playground/HarmonicScope.cinch?raw';
import acousticSource from '../data/playground/AcousticField.cinch?raw';
import orbitalSource from '../data/playground/OrbitalClock.cinch?raw';
import swarmSource from '../data/playground/ResonantSwarm.cinch?raw';

export interface SketchParamSpec {
  label: string;
  defaultValue: number;
  unit: string;
  minDisplay: number;
  maxDisplay: number;
  decimals: number;
}

export interface PlaygroundSketch {
  id: string;
  index: string;
  title: string;
  subtitle: string;
  moduleName: string;
  wasmUrl: string;
  pipeline: string;
  description: string;
  interactionHint: string;
  source: string;
  params: [SketchParamSpec, SketchParamSpec, SketchParamSpec];
}

export const playgroundSketches: PlaygroundSketch[] = [
  {
    id: 'harmonic-scope',
    index: '01',
    title: 'Harmonic Scope',
    subtitle: 'Lissajous VBO + FM Synthesizer',
    moduleName: 'HarmonicScope.cinch',
    wasmUrl: '/playground/harmonic-scope.wasm',
    pipeline: 'WebGL2 dynamic VBO · AudioWorklet FM DSP',
    description:
      'Cinch computes a 256-vertex Lissajous curve into a bounds-checked Bytes buffer and uploads it zero-copy to a WebGL2 vertex buffer, while synthesizing 1024-sample FM audio blocks in linear memory.',
    interactionHint: 'Move across the reticle to phase-shift the beam; click to pluck a harmonic.',
    source: harmonicSource.trimEnd(),
    params: [
      { label: 'Carrier pitch', defaultValue: 0.33, unit: 'Hz', minDisplay: 110, maxDisplay: 440, decimals: 0 },
      { label: 'Harmonic ratio', defaultValue: 0.4, unit: '×', minDisplay: 1.0, maxDisplay: 6.0, decimals: 2 },
      { label: 'FM index', defaultValue: 0.42, unit: 'rad', minDisplay: 0.15, maxDisplay: 4.0, decimals: 2 },
    ],
  },
  {
    id: 'acoustic-field',
    index: '02',
    title: 'Acoustic Field',
    subtitle: 'Chladni Plate + Subtractive Drone',
    moduleName: 'AcousticField.cinch',
    wasmUrl: '/playground/acoustic-field.wasm',
    pipeline: 'WebGL2 shader + 64-bin scope uniform · Cinch lowpass DSP',
    description:
      'Draws 2D standing-wave nodal contours in WebGL2 fed by a live 64-sample analyser trace read back into Wasm, paired with a dual-detuned sawtooth and one-pole lowpass drone.',
    interactionHint: 'Drag across the plate to bend the standing-wave field; click to excite an overtone.',
    source: acousticSource.trimEnd(),
    params: [
      { label: 'Plate mode / root', defaultValue: 0.36, unit: 'Hz', minDisplay: 65, maxDisplay: 220, decimals: 0 },
      { label: 'Filter cutoff', defaultValue: 0.45, unit: '%', minDisplay: 8, maxDisplay: 100, decimals: 0 },
      { label: 'Detune / overtone', defaultValue: 0.35, unit: '¢', minDisplay: 2, maxDisplay: 30, decimals: 1 },
    ],
  },
  {
    id: 'orbital-clock',
    index: '03',
    title: 'Orbital Clock',
    subtitle: '3D SDF Raymarcher + Arpeggiator',
    moduleName: 'OrbitalClock.cinch',
    wasmUrl: '/playground/orbital-clock.wasm',
    pipeline: 'WebGL2 3D SDF raymarch · Web Audio polyphonic graph',
    description:
      'Raymarches concentric moulded torus rings in WebGL2 synchronized to a deterministic Cinch step sequencer that fires filtered polyphonic Web Audio notes and percussive ticks on exact beat crossings.',
    interactionHint: 'Move pointer to tilt the gyroscope; click to chime an upper-octave note.',
    source: orbitalSource.trimEnd(),
    params: [
      { label: 'Clock tempo', defaultValue: 0.38, unit: 'BPM', minDisplay: 60, maxDisplay: 225, decimals: 0 },
      { label: 'Filter brightness', defaultValue: 0.52, unit: 'Hz', minDisplay: 550, maxDisplay: 4150, decimals: 0 },
      { label: 'Scale register', defaultValue: 0.25, unit: 'mode', minDisplay: 0, maxDisplay: 1, decimals: 2 },
    ],
  },
  {
    id: 'resonant-swarm',
    index: '04',
    title: 'Resonant Swarm',
    subtitle: '96-Body Orbital Arena + Chimes',
    moduleName: 'ResonantSwarm.cinch',
    wasmUrl: '/playground/resonant-swarm.wasm',
    pipeline: 'WebGL2 point-sprite VBO · Reactive Web Audio chimes',
    description:
      'Integrates 96 orbital bodies inside Cinch Wasm, streams interleaved (x, y, size, heat) vertices to WebGL2 each frame, and fires pentatonic Web Audio chimes whenever a body crosses the resonant ring.',
    interactionHint: 'Hold pointer to pull the swarm into a gravity well; click for a radial shockwave.',
    source: swarmSource.trimEnd(),
    params: [
      { label: 'Gravity well', defaultValue: 0.44, unit: 'G', minDisplay: 0.14, maxDisplay: 0.86, decimals: 2 },
      { label: 'Orbital damping', defaultValue: 0.22, unit: '%', minDisplay: 0, maxDisplay: 100, decimals: 0 },
      { label: 'Chime density', defaultValue: 0.72, unit: '%', minDisplay: 0, maxDisplay: 100, decimals: 0 },
    ],
  },
];
