// Verify that every compiled Cinch WebGL + Web Audio Wasm module in
// website/public/playground/ instantiates, declares the expected ABI,
// produces non-silent float32 PCM audio, and issues valid WebGL draw calls.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const dir = path.resolve(here, '../public/playground');

const sketches = [
  'harmonic-scope',
  'acoustic-field',
  'orbital-clock',
  'resonant-swarm',
];

for (const slug of sketches) {
  const file = path.join(dir, `${slug}.wasm`);
  const bytes = fs.readFileSync(file);
  const mod = new WebAssembly.Module(bytes);
  const imports = WebAssembly.Module.imports(mod).map((i) => i.name);
  const exports = WebAssembly.Module.exports(mod).map((e) => e.name);

  for (const required of ['memory', 'sketch_init', 'sketch_render', 'sketch_audio', 'sketch_pulse', 'sketch_reset']) {
    if (!exports.includes(required)) {
      throw new Error(`${slug}.wasm missing required export ${required}`);
    }
  }

  let mem;
  let programsCompiled = 0;
  let drawCalls = 0;
  let pcmFrames = 0;
  let pcmRms = 0;
  let noteTriggers = 0;
  const slots = new Float32Array(2048);

  const env = Object.fromEntries(imports.map((name) => [name, () => 0]));
  env.cinch_webgl_canvas_width = () => 800;
  env.cinch_webgl_canvas_height = () => 500;
  env.cinch_webgl_create_program = (vp, vl, fp, fl) => {
    const dec = new TextDecoder();
    const vs = dec.decode(new Uint8Array(mem.buffer, vp >>> 0, vl >>> 0));
    const fsSrc = dec.decode(new Uint8Array(mem.buffer, fp >>> 0, fl >>> 0));
    if (!vs.includes('gl_Position') || !fsSrc.includes('gl_FragColor')) {
      throw new Error(`${slug}.wasm passed invalid GLSL shader sources`);
    }
    return ++programsCompiled;
  };
  env.cinch_webgl_create_buffer = () => 1;
  env.cinch_webgl_get_uniform_location = () => 1;
  env.cinch_webgl_draw_fullscreen_quad = () => { drawCalls++; };
  env.cinch_webgl_draw_vertex_buffer = () => { drawCalls++; };
  env.cinch_audio_sample_rate = () => 48000;
  env.cinch_audio_energy = () => pcmRms;
  env.cinch_audio_trigger_note = () => { noteTriggers++; };
  env.cinch_audio_submit_pcm = (ptr, count) => {
    const view = new Float32Array(mem.buffer, ptr >>> 0, count >>> 0);
    pcmFrames = count >>> 0;
    let sum = 0;
    for (let i = 0; i < view.length; i++) sum += view[i] * view[i];
    pcmRms = Math.sqrt(sum / Math.max(1, view.length));
  };
  env.cinch_slot_get = (idx) => slots[idx & 2047];
  env.cinch_slot_set = (idx, val) => { slots[idx & 2047] = val; };

  const inst = new WebAssembly.Instance(mod, { env });
  mem = inst.exports.memory;
  inst.exports.sketch_init();
  inst.exports.sketch_audio(1024, 48000, 0, 0.35, 0.45, 0.4);
  inst.exports.sketch_render(0.5, 0.016, 0.35, 0.45, 0.4, 0.5, 0.5, 0);
  inst.exports.sketch_pulse(0.4, 0.6, 0.35, 0.45, 0.4);

  if (programsCompiled < 1) throw new Error(`${slug}.wasm compiled 0 shader programs`);
  if (drawCalls < 1) throw new Error(`${slug}.wasm issued 0 WebGL draw calls`);
  if (pcmFrames !== 1024 || !(pcmRms > 0.01)) {
    throw new Error(`${slug}.wasm emitted silent or short PCM (${pcmFrames}, rms=${pcmRms})`);
  }
  if (noteTriggers < 1) throw new Error(`${slug}.wasm sketch_pulse did not trigger audio note`);

  console.log(
    `[ok] ${slug}.wasm (${(bytes.length / 1024).toFixed(1)} KiB): programs=${programsCompiled} draws=${drawCalls} pcm=${pcmFrames} rms=${pcmRms.toFixed(4)} notes=${noteTriggers}`,
  );
}
