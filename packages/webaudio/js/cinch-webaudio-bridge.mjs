// Portable Web Audio API + AudioWorklet PCM host bridge for `cinch/webaudio`.
// Supplies the `env.cinch_audio_*` imports declared in `WebAudio.Raw`.

const WAVEFORMS = ['sine', 'triangle', 'sawtooth', 'square'];
const FILTER_TYPES = ['lowpass', 'highpass', 'bandpass', 'notch'];

const WORKLET_CODE = `
class CinchPcmSinkProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.cap = 16384;
    this.ring = new Float32Array(this.cap);
    this.readPos = 0;
    this.writePos = 0;
    this.avail = 0;
    this.last = 0;
    this.port.onmessage = (event) => {
      const data = event.data;
      if (data === 'clear') {
        this.readPos = 0;
        this.writePos = 0;
        this.avail = 0;
        this.last = 0;
        return;
      }
      if (data instanceof Float32Array) {
        const cap = this.cap;
        for (let i = 0; i < data.length; i++) {
          if (this.avail >= cap - 1) {
            this.readPos = (this.readPos + 1) % cap;
            this.avail--;
          }
          this.ring[this.writePos] = data[i];
          this.writePos = (this.writePos + 1) % cap;
          this.avail++;
        }
      }
    };
  }
  process(_inputs, outputs) {
    const outL = outputs[0]?.[0];
    const outR = outputs[0]?.[1];
    if (!outL) return true;
    const cap = this.cap;
    for (let i = 0; i < outL.length; i++) {
      let sample;
      if (this.avail > 0) {
        sample = this.ring[this.readPos];
        this.readPos = (this.readPos + 1) % cap;
        this.avail--;
        this.last = sample;
      } else {
        this.last *= 0.96;
        sample = this.last;
      }
      outL[i] = sample;
      if (outR) outR[i] = sample;
    }
    return true;
  }
}
registerProcessor('cinch-pcm-sink', CinchPcmSinkProcessor);
`;

export class CinchWebAudioHost {
  constructor() {
    /** @type {AudioContext | null} */
    this.ctx = null;
    /** @type {GainNode | null} */
    this.master = null;
    /** @type {GainNode | null} */
    this.delaySend = null;
    /** @type {AnalyserNode | null} */
    this.analyser = null;
    /** @type {AudioWorkletNode | null} */
    this.worklet = null;
    /** @type {AudioBuffer | null} */
    this.noiseBuffer = null;
    this.workletReady = false;
    this.enabled = false;
    this.volume = 0.65;
    this.sampleRate = 48000;
    /** @type {Map<number, { kind: string, node: AudioNode, extra?: any }>} */
    this.nodes = new Map();
    this.nextNodeId = 1;
    this.scopeBuffer = new Float32Array(256);
    this.lastPcmBlock = new Float32Array(256);
    this.lastEnergy = 0;
  }

  async enable() {
    const AudioCtx = globalThis.AudioContext || globalThis.webkitAudioContext;
    if (!AudioCtx) {
      throw new Error('Web Audio API is unavailable in this browser.');
    }
    if (!this.ctx) {
      this.ctx = new AudioCtx();
      this.sampleRate = this.ctx.sampleRate || 48000;

      const compressor = this.ctx.createDynamicsCompressor();
      compressor.threshold.value = -10;
      compressor.knee.value = 18;
      compressor.ratio.value = 6;
      compressor.attack.value = 0.004;
      compressor.release.value = 0.14;

      this.analyser = this.ctx.createAnalyser();
      this.analyser.fftSize = 512;
      this.analyser.smoothingTimeConstant = 0.72;

      this.master = this.ctx.createGain();
      this.master.gain.value = this.volume;

      // Subtle warm stereo-like tape delay send for note triggers.
      this.delaySend = this.ctx.createGain();
      this.delaySend.gain.value = 0.22;
      const delay = this.ctx.createDelay(1.0);
      delay.delayTime.value = 0.27;
      const feedback = this.ctx.createGain();
      feedback.gain.value = 0.34;
      const delayFilter = this.ctx.createBiquadFilter();
      delayFilter.type = 'lowpass';
      delayFilter.frequency.value = 2400;

      this.delaySend.connect(delay);
      delay.connect(delayFilter);
      delayFilter.connect(feedback);
      feedback.connect(delay);
      delayFilter.connect(this.master);

      this.master.connect(compressor);
      compressor.connect(this.analyser);
      this.analyser.connect(this.ctx.destination);

      // Prebuild a 1s white-noise buffer for percussive voices.
      this.noiseBuffer = this.ctx.createBuffer(1, this.sampleRate, this.sampleRate);
      const data = this.noiseBuffer.getChannelData(0);
      for (let i = 0; i < data.length; i++) {
        data[i] = Math.random() * 2 - 1;
      }

      // Attach AudioWorklet PCM sink for sample-accurate Cinch Wasm DSP.
      if (this.ctx.audioWorklet && typeof Blob !== 'undefined') {
        try {
          const blob = new Blob([WORKLET_CODE], { type: 'application/javascript' });
          const url = URL.createObjectURL(blob);
          await this.ctx.audioWorklet.addModule(url);
          URL.revokeObjectURL(url);
          this.worklet = new AudioWorkletNode(this.ctx, 'cinch-pcm-sink', {
            numberOfInputs: 0,
            numberOfOutputs: 1,
            outputChannelCount: [2],
          });
          this.worklet.connect(this.master);
          this.workletReady = true;
        } catch {
          this.workletReady = false;
        }
      }
    }

    if (this.ctx.state === 'suspended') {
      await this.ctx.resume();
    }
    this.enabled = true;
    this.setVolume(this.volume);
    return this.ctx.state;
  }

  async disable() {
    this.enabled = false;
    if (this.master && this.ctx) {
      const now = this.ctx.currentTime;
      this.master.gain.cancelScheduledValues(now);
      this.master.gain.setTargetAtTime(0, now, 0.02);
    }
    if (this.worklet) {
      this.worklet.port.postMessage('clear');
    }
    if (this.ctx && this.ctx.state === 'running') {
      await this.ctx.suspend();
    }
  }

  setVolume(v) {
    this.volume = Math.max(0, Math.min(1, v));
    if (this.master && this.ctx && this.enabled) {
      const now = this.ctx.currentTime;
      this.master.gain.cancelScheduledValues(now);
      this.master.gain.setTargetAtTime(this.volume, now, 0.015);
    }
  }

  /**
   * Sample the real-time waveform (from AnalyserNode when audio is active,
   * or from the latest Cinch Wasm PCM block when muted so the oscilloscope stays live).
   */
  getScopeSamples(out = this.scopeBuffer) {
    if (this.analyser && this.enabled && this.ctx?.state === 'running') {
      this.analyser.getFloatTimeDomainData(out);
      let sum = 0;
      for (let i = 0; i < out.length; i++) sum += out[i] * out[i];
      this.lastEnergy = Math.sqrt(sum / out.length);
      return out;
    }
    const src = this.lastPcmBlock;
    const n = Math.min(out.length, src.length);
    let sum = 0;
    for (let i = 0; i < n; i++) {
      out[i] = src[i];
      sum += src[i] * src[i];
    }
    this.lastEnergy = n > 0 ? Math.sqrt(sum / n) : 0;
    return out;
  }

  /**
   * Build the `env` WebAssembly import entries backed by this AudioContext.
   * @param {() => WebAssembly.Memory} getMemory
   */
  getImports(getMemory) {
    return {
      cinch_audio_sample_rate: () => this.sampleRate,
      cinch_audio_current_time: () => (this.ctx ? this.ctx.currentTime : 0),
      cinch_audio_master_gain: (g) => {
        this.setVolume(g);
      },
      cinch_audio_create_osc: (waveKind, freq) => {
        if (!this.ctx) return 0;
        const osc = this.ctx.createOscillator();
        osc.type = WAVEFORMS[waveKind >>> 0] ?? 'sine';
        osc.frequency.value = Math.max(20, Math.min(20000, freq));
        osc.start();
        const id = this.nextNodeId++;
        this.nodes.set(id, { kind: 'osc', node: osc });
        return id;
      },
      cinch_audio_create_gain: (gain) => {
        if (!this.ctx) return 0;
        const node = this.ctx.createGain();
        node.gain.value = gain;
        const id = this.nextNodeId++;
        this.nodes.set(id, { kind: 'gain', node });
        return id;
      },
      cinch_audio_create_filter: (filterKind, freq, q) => {
        if (!this.ctx) return 0;
        const node = this.ctx.createBiquadFilter();
        node.type = FILTER_TYPES[filterKind >>> 0] ?? 'lowpass';
        node.frequency.value = Math.max(40, Math.min(18000, freq));
        node.Q.value = Math.max(0.1, Math.min(24, q));
        const id = this.nextNodeId++;
        this.nodes.set(id, { kind: 'filter', node });
        return id;
      },
      cinch_audio_create_delay: (delaySec, feedback, wet) => {
        if (!this.ctx || !this.master) return 0;
        const input = this.ctx.createGain();
        const delay = this.ctx.createDelay(2.0);
        delay.delayTime.value = Math.max(0.01, Math.min(1.5, delaySec));
        const fb = this.ctx.createGain();
        fb.gain.value = Math.max(0, Math.min(0.88, feedback));
        const wetGain = this.ctx.createGain();
        wetGain.gain.value = Math.max(0, Math.min(1, wet));
        input.connect(delay);
        delay.connect(fb);
        fb.connect(delay);
        delay.connect(wetGain);
        wetGain.connect(this.master);
        const id = this.nextNodeId++;
        this.nodes.set(id, { kind: 'delay', node: input, extra: [delay, fb, wetGain] });
        return id;
      },
      cinch_audio_connect: (srcId, dstId) => {
        const src = this.nodes.get(srcId >>> 0);
        if (!src || !this.master) return;
        if ((dstId >>> 0) === 0) {
          src.node.connect(this.master);
        } else {
          const dst = this.nodes.get(dstId >>> 0);
          if (dst) src.node.connect(dst.node);
        }
      },
      cinch_audio_set_freq: (nodeId, freq, rampSec) => {
        const entry = this.nodes.get(nodeId >>> 0);
        if (!entry || entry.kind !== 'osc' || !this.ctx) return;
        const osc = /** @type {OscillatorNode} */ (entry.node);
        const target = Math.max(20, Math.min(20000, freq));
        const now = this.ctx.currentTime;
        if (rampSec > 0.001) {
          osc.frequency.setTargetAtTime(target, now, rampSec);
        } else {
          osc.frequency.setValueAtTime(target, now);
        }
      },
      cinch_audio_set_gain: (nodeId, gain, rampSec) => {
        const entry = this.nodes.get(nodeId >>> 0);
        if (!entry || entry.kind !== 'gain' || !this.ctx) return;
        const g = /** @type {GainNode} */ (entry.node);
        const now = this.ctx.currentTime;
        if (rampSec > 0.001) {
          g.gain.setTargetAtTime(gain, now, rampSec);
        } else {
          g.gain.setValueAtTime(gain, now);
        }
      },
      cinch_audio_set_filter: (nodeId, freq, q, rampSec) => {
        const entry = this.nodes.get(nodeId >>> 0);
        if (!entry || entry.kind !== 'filter' || !this.ctx) return;
        const f = /** @type {BiquadFilterNode} */ (entry.node);
        const now = this.ctx.currentTime;
        const hz = Math.max(40, Math.min(18000, freq));
        const qv = Math.max(0.1, Math.min(24, q));
        if (rampSec > 0.001) {
          f.frequency.setTargetAtTime(hz, now, rampSec);
          f.Q.setTargetAtTime(qv, now, rampSec);
        } else {
          f.frequency.setValueAtTime(hz, now);
          f.Q.setValueAtTime(qv, now);
        }
      },
      cinch_audio_trigger_note: (waveKind, freq, gain, attack, decay, filterHz) => {
        // Record a short synthetic trace for visual feedback even before audio unlock.
        const safeFreq = Math.max(30, Math.min(8000, freq));
        const safeGain = Math.max(0.001, Math.min(0.6, gain));
        if (!this.enabled || !this.ctx || !this.master || this.ctx.state !== 'running') {
          const n = this.lastPcmBlock.length;
          for (let i = 0; i < n; i++) {
            const env = Math.exp((-i / n) * 2.5);
            this.lastPcmBlock[i] = Math.sin((i / n) * Math.PI * 2 * Math.max(1, safeFreq / 110)) * safeGain * env;
          }
          return;
        }
        const now = this.ctx.currentTime;
        const atk = Math.max(0.003, Math.min(0.5, attack));
        const dec = Math.max(0.03, Math.min(3.0, decay));

        const osc = this.ctx.createOscillator();
        osc.type = WAVEFORMS[waveKind >>> 0] ?? 'triangle';
        osc.frequency.setValueAtTime(safeFreq, now);

        const filt = this.ctx.createBiquadFilter();
        filt.type = 'lowpass';
        const fStart = Math.max(120, Math.min(12000, filterHz));
        filt.frequency.setValueAtTime(fStart, now);
        filt.frequency.exponentialRampToValueAtTime(Math.max(140, fStart * 0.28), now + atk + dec);
        filt.Q.value = 1.6;

        const env = this.ctx.createGain();
        env.gain.setValueAtTime(0.0001, now);
        env.gain.linearRampToValueAtTime(safeGain, now + atk);
        env.gain.exponentialRampToValueAtTime(0.0001, now + atk + dec);

        osc.connect(filt);
        filt.connect(env);
        env.connect(this.master);
        if (this.delaySend) env.connect(this.delaySend);

        osc.start(now);
        osc.stop(now + atk + dec + 0.04);
        osc.onended = () => {
          osc.disconnect();
          filt.disconnect();
          env.disconnect();
        };
      },
      cinch_audio_trigger_perc: (pitchHz, decay, gain, noiseMix) => {
        if (!this.enabled || !this.ctx || !this.master || this.ctx.state !== 'running') return;
        const now = this.ctx.currentTime;
        const dec = Math.max(0.02, Math.min(1.0, decay));
        const safeGain = Math.max(0.001, Math.min(0.5, gain));

        const osc = this.ctx.createOscillator();
        osc.type = 'sine';
        osc.frequency.setValueAtTime(Math.max(40, pitchHz * 2.2), now);
        osc.frequency.exponentialRampToValueAtTime(Math.max(32, pitchHz * 0.45), now + dec);

        const env = this.ctx.createGain();
        env.gain.setValueAtTime(safeGain, now);
        env.gain.exponentialRampToValueAtTime(0.0001, now + dec);

        osc.connect(env);
        env.connect(this.master);
        osc.start(now);
        osc.stop(now + dec + 0.02);
        osc.onended = () => {
          osc.disconnect();
          env.disconnect();
        };

        if (noiseMix > 0.02 && this.noiseBuffer) {
          const src = this.ctx.createBufferSource();
          src.buffer = this.noiseBuffer;
          const bp = this.ctx.createBiquadFilter();
          bp.type = 'bandpass';
          bp.frequency.value = Math.max(300, pitchHz * 3.5);
          bp.Q.value = 1.4;
          const nEnv = this.ctx.createGain();
          nEnv.gain.setValueAtTime(safeGain * Math.min(1, noiseMix), now);
          nEnv.gain.exponentialRampToValueAtTime(0.0001, now + dec * 0.65);
          src.connect(bp);
          bp.connect(nEnv);
          nEnv.connect(this.master);
          src.start(now);
          src.stop(now + dec * 0.7);
          src.onended = () => {
            src.disconnect();
            bp.disconnect();
            nEnv.disconnect();
          };
        }
      },
      cinch_audio_submit_pcm: (ptr, count) => {
        const n = count >>> 0;
        if (n === 0) return;
        const mem = getMemory();
        const view = new Float32Array(mem.buffer, ptr >>> 0, n);
        // Always capture the latest block so the oscilloscope and WebGL shaders
        // can reflect the real Cinch DSP waveform even while muted.
        const copyLen = Math.min(this.lastPcmBlock.length, n);
        for (let i = 0; i < copyLen; i++) {
          this.lastPcmBlock[i] = view[Math.floor((i * n) / copyLen)];
        }
        let sum = 0;
        for (let i = 0; i < copyLen; i++) sum += this.lastPcmBlock[i] * this.lastPcmBlock[i];
        this.lastEnergy = Math.sqrt(sum / Math.max(1, copyLen));

        if (this.enabled && this.worklet && this.workletReady && this.ctx?.state === 'running') {
          const chunk = new Float32Array(view);
          this.worklet.port.postMessage(chunk, [chunk.buffer]);
        }
      },
      cinch_audio_read_scope: (ptr, count) => {
        const n = Math.min(count >>> 0, this.scopeBuffer.length);
        if (n === 0) return 0;
        const samples = this.getScopeSamples(this.scopeBuffer);
        const mem = getMemory();
        const dst = new Float32Array(mem.buffer, ptr >>> 0, n);
        for (let i = 0; i < n; i++) {
          dst[i] = samples[Math.floor((i * samples.length) / n)];
        }
        return n;
      },
      cinch_audio_energy: () => this.lastEnergy,
    };
  }

  resetNodes() {
    for (const entry of this.nodes.values()) {
      try {
        if (entry.kind === 'osc') /** @type {OscillatorNode} */ (entry.node).stop();
      } catch {
        // already stopped
      }
      try {
        entry.node.disconnect();
      } catch {
        // ignore
      }
      if (entry.extra) {
        for (const extraNode of entry.extra) {
          try {
            extraNode.disconnect();
          } catch {
            // ignore
          }
        }
      }
    }
    this.nodes.clear();
    this.nextNodeId = 1;
    this.lastPcmBlock.fill(0);
    this.lastEnergy = 0;
    if (this.worklet) {
      this.worklet.port.postMessage('clear');
    }
  }

  async dispose() {
    this.resetNodes();
    if (this.ctx) {
      await this.ctx.close();
      this.ctx = null;
      this.master = null;
      this.delaySend = null;
      this.analyser = null;
      this.worklet = null;
      this.workletReady = false;
      this.enabled = false;
    }
  }
}
