// Typed browser WebGL2/WebGL1 host bridge for `cinch/webgl` Wasm modules.
// Mirrors `packages/webgl/js/cinch-webgl-bridge.mjs` for Astro/Vite bundling.

const decoder = new TextDecoder('utf-8');

export class CinchWebGLHost {
  readonly canvas: HTMLCanvasElement;
  readonly gl: WebGL2RenderingContext | WebGLRenderingContext;
  readonly isWebGL2: boolean;

  private readonly programs = new Map<number, WebGLProgram>();
  private readonly buffers = new Map<number, WebGLBuffer>();
  private readonly uniforms = new Map<number, WebGLUniformLocation>();
  private readonly uniformCache = new Map<string, number>();
  private nextProgramId = 1;
  private nextBufferId = 1;
  private nextUniformId = 1;
  private quadBuffer: WebGLBuffer | null;

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    const attrs: WebGLContextAttributes = {
      alpha: false,
      antialias: true,
      depth: false,
      stencil: false,
      preserveDrawingBuffer: true,
      powerPreference: 'high-performance',
    };
    const gl = canvas.getContext('webgl2', attrs) ?? canvas.getContext('webgl', attrs);
    if (!gl) {
      throw new Error('WebGL is unavailable in this browser context.');
    }
    this.gl = gl;
    this.isWebGL2 =
      typeof WebGL2RenderingContext !== 'undefined' && gl instanceof WebGL2RenderingContext;
    this.quadBuffer = this.createQuadBuffer();
  }

  private createQuadBuffer(): WebGLBuffer | null {
    const gl = this.gl;
    const buf = gl.createBuffer();
    if (!buf) return null;
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    return buf;
  }

  getImports(getMemory: () => WebAssembly.Memory): Record<string, WebAssembly.ImportValue> {
    const gl = this.gl;
    const readStr = (ptr: number, len: number) => {
      const mem = getMemory();
      return decoder.decode(new Uint8Array(mem.buffer, ptr >>> 0, len >>> 0));
    };

    return {
      cinch_webgl_viewport: (x: number, y: number, w: number, h: number) => {
        gl.viewport(x | 0, y | 0, w | 0, h | 0);
      },
      cinch_webgl_clear_color: (r: number, g: number, b: number, a: number) => {
        gl.clearColor(r, g, b, a);
      },
      cinch_webgl_clear: (mask: number) => {
        gl.clear(mask >>> 0);
      },
      cinch_webgl_enable: (cap: number) => {
        gl.enable(cap >>> 0);
      },
      cinch_webgl_disable: (cap: number) => {
        gl.disable(cap >>> 0);
      },
      cinch_webgl_blend_func: (sfactor: number, dfactor: number) => {
        gl.blendFunc(sfactor >>> 0, dfactor >>> 0);
      },
      cinch_webgl_create_program: (vptr: number, vlen: number, fptr: number, flen: number) => {
        const vsrc = readStr(vptr, vlen);
        const fsrc = readStr(fptr, flen);
        const vs = gl.createShader(gl.VERTEX_SHADER);
        const fs = gl.createShader(gl.FRAGMENT_SHADER);
        if (!vs || !fs) return 0;

        gl.shaderSource(vs, vsrc);
        gl.compileShader(vs);
        if (!gl.getShaderParameter(vs, gl.COMPILE_STATUS)) {
          const log = gl.getShaderInfoLog(vs) ?? 'unknown vertex shader error';
          gl.deleteShader(vs);
          gl.deleteShader(fs);
          throw new Error(`Vertex shader compile error:\n${log}`);
        }

        gl.shaderSource(fs, fsrc);
        gl.compileShader(fs);
        if (!gl.getShaderParameter(fs, gl.COMPILE_STATUS)) {
          const log = gl.getShaderInfoLog(fs) ?? 'unknown fragment shader error';
          gl.deleteShader(vs);
          gl.deleteShader(fs);
          throw new Error(`Fragment shader compile error:\n${log}`);
        }

        const prog = gl.createProgram();
        if (!prog) return 0;
        gl.attachShader(prog, vs);
        gl.attachShader(prog, fs);
        gl.bindAttribLocation(prog, 0, 'a_pos');
        gl.bindAttribLocation(prog, 1, 'a_data');
        gl.linkProgram(prog);
        gl.deleteShader(vs);
        gl.deleteShader(fs);

        if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
          const log = gl.getProgramInfoLog(prog) ?? 'unknown link error';
          gl.deleteProgram(prog);
          throw new Error(`Shader program link error:\n${log}`);
        }

        const id = this.nextProgramId++;
        this.programs.set(id, prog);
        return id;
      },
      cinch_webgl_use_program: (progId: number) => {
        gl.useProgram(this.programs.get(progId >>> 0) ?? null);
      },
      cinch_webgl_get_uniform_location: (progId: number, ptr: number, len: number) => {
        const pid = progId >>> 0;
        const prog = this.programs.get(pid);
        if (!prog) return -1;
        const name = readStr(ptr, len);
        const key = `${pid}:${name}`;
        const cached = this.uniformCache.get(key);
        if (cached !== undefined) return cached;
        const loc = gl.getUniformLocation(prog, name);
        if (loc === null) {
          this.uniformCache.set(key, -1);
          return -1;
        }
        const id = this.nextUniformId++;
        this.uniforms.set(id, loc);
        this.uniformCache.set(key, id);
        return id;
      },
      cinch_webgl_uniform1f: (locId: number, v0: number) => {
        const loc = this.uniforms.get(locId | 0);
        if (loc) gl.uniform1f(loc, v0);
      },
      cinch_webgl_uniform2f: (locId: number, v0: number, v1: number) => {
        const loc = this.uniforms.get(locId | 0);
        if (loc) gl.uniform2f(loc, v0, v1);
      },
      cinch_webgl_uniform3f: (locId: number, v0: number, v1: number, v2: number) => {
        const loc = this.uniforms.get(locId | 0);
        if (loc) gl.uniform3f(loc, v0, v1, v2);
      },
      cinch_webgl_uniform4f: (locId: number, v0: number, v1: number, v2: number, v3: number) => {
        const loc = this.uniforms.get(locId | 0);
        if (loc) gl.uniform4f(loc, v0, v1, v2, v3);
      },
      cinch_webgl_uniform1i: (locId: number, v0: number) => {
        const loc = this.uniforms.get(locId | 0);
        if (loc) gl.uniform1i(loc, v0 | 0);
      },
      cinch_webgl_uniform1fv: (locId: number, ptr: number, count: number) => {
        const loc = this.uniforms.get(locId | 0);
        if (!loc || (count >>> 0) === 0) return;
        const mem = getMemory();
        const view = new Float32Array(mem.buffer, ptr >>> 0, count >>> 0);
        gl.uniform1fv(loc, view);
      },
      cinch_webgl_create_buffer: () => {
        const buf = gl.createBuffer();
        if (!buf) return 0;
        const id = this.nextBufferId++;
        this.buffers.set(id, buf);
        return id;
      },
      cinch_webgl_upload_f32_buffer: (
        bufId: number,
        target: number,
        ptr: number,
        count: number,
        usage: number,
      ) => {
        const buf = this.buffers.get(bufId >>> 0);
        if (!buf) return;
        const mem = getMemory();
        const view = new Float32Array(mem.buffer, ptr >>> 0, count >>> 0);
        gl.bindBuffer(target >>> 0, buf);
        gl.bufferData(target >>> 0, view, usage >>> 0);
      },
      cinch_webgl_draw_vertex_buffer: (
        bufId: number,
        mode: number,
        strideFloats: number,
        a0Size: number,
        a1Size: number,
        vertCount: number,
      ) => {
        const buf = this.buffers.get(bufId >>> 0);
        if (!buf || (vertCount | 0) <= 0) return;
        const stride = (strideFloats | 0) * 4;
        gl.bindBuffer(gl.ARRAY_BUFFER, buf);
        gl.enableVertexAttribArray(0);
        gl.vertexAttribPointer(0, a0Size | 0, gl.FLOAT, false, stride, 0);
        if ((a1Size | 0) > 0) {
          gl.enableVertexAttribArray(1);
          gl.vertexAttribPointer(1, a1Size | 0, gl.FLOAT, false, stride, (a0Size | 0) * 4);
        } else {
          gl.disableVertexAttribArray(1);
        }
        gl.drawArrays(mode >>> 0, 0, vertCount | 0);
      },
      cinch_webgl_draw_fullscreen_quad: () => {
        gl.bindBuffer(gl.ARRAY_BUFFER, this.quadBuffer);
        gl.enableVertexAttribArray(0);
        gl.disableVertexAttribArray(1);
        gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      },
      cinch_webgl_draw_arrays: (mode: number, first: number, count: number) => {
        gl.drawArrays(mode >>> 0, first | 0, count | 0);
      },
      cinch_webgl_canvas_width: () => this.canvas.width | 0,
      cinch_webgl_canvas_height: () => this.canvas.height | 0,
    };
  }

  resetResources(): void {
    const gl = this.gl;
    gl.useProgram(null);
    for (const prog of this.programs.values()) gl.deleteProgram(prog);
    for (const buf of this.buffers.values()) gl.deleteBuffer(buf);
    this.programs.clear();
    this.buffers.clear();
    this.uniforms.clear();
    this.uniformCache.clear();
    this.nextProgramId = 1;
    this.nextBufferId = 1;
    this.nextUniformId = 1;
  }

  dispose(): void {
    this.resetResources();
    if (this.quadBuffer) {
      this.gl.deleteBuffer(this.quadBuffer);
      this.quadBuffer = null;
    }
  }
}
