// Typed browser Web Audio API + clock-locked AudioWorklet PCM host bridge for `cinch/webaudio`.
// Mirrors `packages/webaudio/js/cinch-webaudio-bridge.mjs` for Astro/Vite bundling.

const WAVEFORMS: OscillatorType[] = ['sine', 'triangle', 'sawtooth', 'square'];
const FILTER_TYPES: BiquadFilterType[] = ['lowpass', 'highpass', 'bandpass', 'notch'];

export type PcmPuller = (frames: number, sampleRate: number) => void;

const WORKLET_CODE = `
class CinchPcmSinkProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.cap = 32768;
    this.mask = this.cap - 1;
    this.ring = new Float32Array(this.cap);
    this.readPos = 0;
    this.writePos = 0;
    this.avail = 0;
    this.pending = 0;
    this.chunkSize = 512;
    this.primeFill = 1024;
    this.targetFill = 2048;
    this.priming = true;
    this.fadeLen = 64;
    this.fadePos = 0;
    this.fadeFrom = 0;
    this.last = 0;
    this.underruns = 0;
    this.port.onmessage = (event) => {
      const data = event.data;
      if (data === 'clear') {
        this.readPos = 0;
        this.writePos = 0;
        this.avail = 0;
        this.pending = 0;
        this.priming = true;
        this.fadePos = 0;
        this.fadeFrom = this.last;
        return;
      }
      if (data && typeof data === 'object' && data.type === 'config') {
        if (typeof data.chunkSize === 'number' && data.chunkSize >= 128) this.chunkSize = data.chunkSize | 0;
        if (typeof data.primeFill === 'number' && data.primeFill >= 256) this.primeFill = data.primeFill | 0;
        if (typeof data.targetFill === 'number' && data.targetFill >= this.primeFill) this.targetFill = data.targetFill | 0;
        return;
      }
      if (data instanceof Float32Array) {
        const len = data.length;
        this.pending = Math.max(0, this.pending - len);
        const mask = this.mask;
        const maxAvail = this.cap - 1;
        for (let i = 0; i < len; i++) {
          if (this.avail >= maxAvail) {
            // Ring should never fill under demand-pull; drop oldest safely if abused.
            this.readPos = (this.readPos + 1) & mask;
            this.avail--;
          }
          this.ring[this.writePos] = data[i];
          this.writePos = (this.writePos + 1) & mask;
          this.avail++;
        }
        if (this.priming && this.avail >= this.primeFill) {
          this.priming = false;
          this.fadePos = 0;
          this.fadeFrom = this.last;
        }
      }
    };
  }
  requestMore() {
    let deficit = this.targetFill - (this.avail + this.pending);
    while (deficit >= this.chunkSize) {
      this.pending += this.chunkSize;
      deficit -= this.chunkSize;
      this.port.postMessage({ type: 'need', frames: this.chunkSize });
    }
  }
  process(_inputs, outputs) {
    const outL = outputs[0]?.[0];
    const outR = outputs[0]?.[1];
    if (!outL) return true;
    const mask = this.mask;
    const n = outL.length;

    if (this.priming) {
      for (let i = 0; i < n; i++) {
        this.last *= 0.985;
        outL[i] = this.last;
        if (outR) outR[i] = this.last;
      }
      this.requestMore();
      return true;
    }

    for (let i = 0; i < n; i++) {
      let sample;
      if (this.avail > 0) {
        sample = this.ring[this.readPos];
        this.readPos = (this.readPos + 1) & mask;
        this.avail--;
        if (this.fadePos < this.fadeLen) {
          const t = (this.fadePos + 1) / this.fadeLen;
          sample = this.fadeFrom + (sample - this.fadeFrom) * t;
          this.fadePos++;
        }
        this.last = sample;
      } else {
        this.underruns++;
        this.last *= 0.992;
        sample = this.last;
        this.priming = true;
        this.fadePos = 0;
        this.fadeFrom = this.last;
      }
      outL[i] = sample;
      if (outR) outR[i] = sample;
    }

    this.requestMore();
    return true;
  }
}
registerProcessor('cinch-pcm-sink', CinchPcmSinkProcessor);
`;

interface ManagedNode {
  kind: 'osc' | 'gain' | 'filter' | 'delay';
  node: AudioNode;
  extra?: AudioNode[];
}

export class CinchWebAudioHost {
  private ctx: AudioContext | null = null;
  private master: GainNode | null = null;
  private delaySend: GainNode | null = null;
  private analyser: AnalyserNode | null = null;
  private worklet: AudioWorkletNode | null = null;
  private noiseBuffer: AudioBuffer | null = null;
  private workletReady = false;
  private readonly nodes = new Map<number, ManagedNode>();
  private nextNodeId = 1;
  private pcmPuller: PcmPuller | null = null;
  private readonly chunkSize = 512;
  private readonly primeFill = 1024;
  private readonly targetFill = 2048;

  enabled = false;
  volume = 0.65;
  sampleRate = 48000;
  readonly scopeBuffer = new Float32Array(256);
  readonly lastPcmBlock = new Float32Array(256);
  lastEnergy = 0;

  setPcmPuller(puller: PcmPuller | null): void {
    this.pcmPuller = puller;
    if (puller && this.enabled && this.workletReady && this.ctx?.state === 'running') {
      this.primeStream();
    }
  }

  primeStream(): void {
    if (!this.enabled || !this.worklet || !this.workletReady || !this.pcmPuller) return;
    this.worklet.port.postMessage('clear');
    const blocks = Math.max(2, Math.ceil(this.targetFill / this.chunkSize));
    for (let i = 0; i < blocks; i++) {
      this.pcmPuller(this.chunkSize, this.sampleRate);
    }
  }

  async enable(): Promise<AudioContextState> {
    const AudioCtx =
      window.AudioContext ||
      (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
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
      // Start silent and ramp cleanly on enable so initial audio never pops.
      this.master.gain.value = 0;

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

      this.noiseBuffer = this.ctx.createBuffer(1, this.sampleRate, this.sampleRate);
      const data = this.noiseBuffer.getChannelData(0);
      for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;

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
          this.worklet.port.onmessage = (event) => {
            const msg = event.data as { type?: string; frames?: number } | null;
            if (msg?.type === 'need' && this.enabled && this.pcmPuller) {
              const frames = typeof msg.frames === 'number' && msg.frames > 0 ? msg.frames : this.chunkSize;
              this.pcmPuller(frames, this.sampleRate);
            }
          };
          this.worklet.port.postMessage({
            type: 'config',
            chunkSize: this.chunkSize,
            primeFill: this.primeFill,
            targetFill: this.targetFill,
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
    this.primeStream();
    if (this.master && this.ctx) {
      const now = this.ctx.currentTime;
      this.master.gain.cancelScheduledValues(now);
      this.master.gain.setValueAtTime(this.master.gain.value, now);
      this.master.gain.setTargetAtTime(this.volume, now, 0.015);
    }
    return this.ctx.state;
  }

  async disable(): Promise<void> {
    this.enabled = false;
    if (this.master && this.ctx) {
      const now = this.ctx.currentTime;
      this.master.gain.cancelScheduledValues(now);
      this.master.gain.setValueAtTime(this.master.gain.value, now);
      this.master.gain.setTargetAtTime(0, now, 0.012);
      // Wait for the fade-out ramp to finish before suspending so output never clicks.
      await new Promise((resolve) => window.setTimeout(resolve, 45));
    }
    if (this.worklet) this.worklet.port.postMessage('clear');
    if (this.ctx && this.ctx.state === 'running' && !this.enabled) {
      await this.ctx.suspend();
    }
  }

  setVolume(v: number): void {
    this.volume = Math.max(0, Math.min(1, v));
    if (this.master && this.ctx && this.enabled) {
      const now = this.ctx.currentTime;
      this.master.gain.cancelScheduledValues(now);
      this.master.gain.setValueAtTime(this.master.gain.value, now);
      this.master.gain.setTargetAtTime(this.volume, now, 0.015);
    }
  }

  getScopeSamples(out: Float32Array<ArrayBuffer> = this.scopeBuffer): Float32Array<ArrayBuffer> {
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

  getImports(getMemory: () => WebAssembly.Memory): Record<string, WebAssembly.ImportValue> {
    return {
      cinch_audio_sample_rate: () => this.sampleRate,
      cinch_audio_current_time: () => (this.ctx ? this.ctx.currentTime : 0),
      cinch_audio_master_gain: (g: number) => this.setVolume(g),
      cinch_audio_create_osc: (waveKind: number, freq: number) => {
        if (!this.ctx) return 0;
        const osc = this.ctx.createOscillator();
        osc.type = WAVEFORMS[waveKind >>> 0] ?? 'sine';
        osc.frequency.value = Math.max(20, Math.min(20000, freq));
        osc.start();
        const id = this.nextNodeId++;
        this.nodes.set(id, { kind: 'osc', node: osc });
        return id;
      },
      cinch_audio_create_gain: (gain: number) => {
        if (!this.ctx) return 0;
        const node = this.ctx.createGain();
        node.gain.value = gain;
        const id = this.nextNodeId++;
        this.nodes.set(id, { kind: 'gain', node });
        return id;
      },
      cinch_audio_create_filter: (filterKind: number, freq: number, q: number) => {
        if (!this.ctx) return 0;
        const node = this.ctx.createBiquadFilter();
        node.type = FILTER_TYPES[filterKind >>> 0] ?? 'lowpass';
        node.frequency.value = Math.max(40, Math.min(18000, freq));
        node.Q.value = Math.max(0.1, Math.min(24, q));
        const id = this.nextNodeId++;
        this.nodes.set(id, { kind: 'filter', node });
        return id;
      },
      cinch_audio_create_delay: (delaySec: number, feedback: number, wet: number) => {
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
      cinch_audio_connect: (srcId: number, dstId: number) => {
        const src = this.nodes.get(srcId >>> 0);
        if (!src || !this.master) return;
        if ((dstId >>> 0) === 0) src.node.connect(this.master);
        else this.nodes.get(dstId >>> 0) && src.node.connect(this.nodes.get(dstId >>> 0)!.node);
      },
      cinch_audio_set_freq: (nodeId: number, freq: number, rampSec: number) => {
        const entry = this.nodes.get(nodeId >>> 0);
        if (!entry || entry.kind !== 'osc' || !this.ctx) return;
        const osc = entry.node as OscillatorNode;
        const target = Math.max(20, Math.min(20000, freq));
        const now = this.ctx.currentTime;
        if (rampSec > 0.001) osc.frequency.setTargetAtTime(target, now, rampSec);
        else osc.frequency.setValueAtTime(target, now);
      },
      cinch_audio_set_gain: (nodeId: number, gain: number, rampSec: number) => {
        const entry = this.nodes.get(nodeId >>> 0);
        if (!entry || entry.kind !== 'gain' || !this.ctx) return;
        const g = entry.node as GainNode;
        const now = this.ctx.currentTime;
        if (rampSec > 0.001) g.gain.setTargetAtTime(gain, now, rampSec);
        else g.gain.setValueAtTime(gain, now);
      },
      cinch_audio_set_filter: (nodeId: number, freq: number, q: number, rampSec: number) => {
        const entry = this.nodes.get(nodeId >>> 0);
        if (!entry || entry.kind !== 'filter' || !this.ctx) return;
        const f = entry.node as BiquadFilterNode;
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
      cinch_audio_trigger_note: (
        waveKind: number,
        freq: number,
        gain: number,
        attack: number,
        decay: number,
        filterHz: number,
      ) => {
        const safeFreq = Math.max(30, Math.min(8000, freq));
        const safeGain = Math.max(0.001, Math.min(0.6, gain));
        if (!this.enabled || !this.ctx || !this.master || this.ctx.state !== 'running') {
          const n = this.lastPcmBlock.length;
          for (let i = 0; i < n; i++) {
            const env = Math.exp((-i / n) * 2.5);
            this.lastPcmBlock[i] =
              Math.sin((i / n) * Math.PI * 2 * Math.max(1, safeFreq / 110)) * safeGain * env;
          }
          return;
        }
        const now = this.ctx.currentTime;
        const atk = Math.max(0.005, Math.min(0.5, attack));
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
        env.gain.linearRampToValueAtTime(0, now + atk + dec + 0.012);

        osc.connect(filt);
        filt.connect(env);
        env.connect(this.master);
        if (this.delaySend) env.connect(this.delaySend);

        osc.start(now);
        osc.stop(now + atk + dec + 0.025);
        osc.onended = () => {
          osc.disconnect();
          filt.disconnect();
          env.disconnect();
        };
      },
      cinch_audio_trigger_perc: (
        pitchHz: number,
        decay: number,
        gain: number,
        noiseMix: number,
      ) => {
        if (!this.enabled || !this.ctx || !this.master || this.ctx.state !== 'running') return;
        const now = this.ctx.currentTime;
        const dec = Math.max(0.02, Math.min(1.0, decay));
        const safeGain = Math.max(0.001, Math.min(0.5, gain));
        const microAtk = 0.0025;

        const osc = this.ctx.createOscillator();
        osc.type = 'sine';
        osc.frequency.setValueAtTime(Math.max(40, pitchHz * 2.2), now);
        osc.frequency.exponentialRampToValueAtTime(Math.max(32, pitchHz * 0.45), now + dec);

        const env = this.ctx.createGain();
        env.gain.setValueAtTime(0.0001, now);
        env.gain.linearRampToValueAtTime(safeGain, now + microAtk);
        env.gain.exponentialRampToValueAtTime(0.0001, now + microAtk + dec);
        env.gain.linearRampToValueAtTime(0, now + microAtk + dec + 0.008);

        osc.connect(env);
        env.connect(this.master);
        osc.start(now);
        osc.stop(now + microAtk + dec + 0.015);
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
          nEnv.gain.setValueAtTime(0.0001, now);
          nEnv.gain.linearRampToValueAtTime(safeGain * Math.min(1, noiseMix), now + microAtk);
          nEnv.gain.exponentialRampToValueAtTime(0.0001, now + microAtk + dec * 0.65);
          nEnv.gain.linearRampToValueAtTime(0, now + microAtk + dec * 0.65 + 0.008);
          src.connect(bp);
          bp.connect(nEnv);
          nEnv.connect(this.master);
          src.start(now);
          src.stop(now + microAtk + dec * 0.65 + 0.015);
          src.onended = () => {
            src.disconnect();
            bp.disconnect();
            nEnv.disconnect();
          };
        }
      },
      cinch_audio_submit_pcm: (ptr: number, count: number) => {
        const n = count >>> 0;
        if (n === 0) return;
        const mem = getMemory();
        const view = new Float32Array(mem.buffer, ptr >>> 0, n);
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
      cinch_audio_read_scope: (ptr: number, count: number) => {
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

  resetNodes(): void {
    for (const entry of this.nodes.values()) {
      try {
        if (entry.kind === 'osc') (entry.node as OscillatorNode).stop();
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
    if (this.worklet) this.worklet.port.postMessage('clear');
  }

  async dispose(): Promise<void> {
    this.pcmPuller = null;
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
