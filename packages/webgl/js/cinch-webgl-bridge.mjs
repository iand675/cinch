// Portable WebGL2 / WebGL1 host bridge for `cinch/webgl` WebAssembly modules.
// Supplies the `env.cinch_webgl_*` imports declared in `WebGL.Raw`.

const decoder = new TextDecoder('utf-8');

export class CinchWebGLHost {
  /**
   * @param {HTMLCanvasElement} canvas
   * @param {WebGL2RenderingContext | WebGLRenderingContext} [existingGl]
   */
  constructor(canvas, existingGl) {
    this.canvas = canvas;
    const attrs = {
      alpha: false,
      antialias: true,
      depth: false,
      stencil: false,
      preserveDrawingBuffer: true,
      powerPreference: 'high-performance',
    };
    const gl =
      existingGl ??
      canvas.getContext('webgl2', attrs) ??
      canvas.getContext('webgl', attrs);
    if (!gl) {
      throw new Error('WebGL is unavailable in this browser context.');
    }
    this.gl = gl;
    this.isWebGL2 = typeof WebGL2RenderingContext !== 'undefined' && gl instanceof WebGL2RenderingContext;
    /** @type {Map<number, WebGLProgram>} */
    this.programs = new Map();
    /** @type {Map<number, WebGLBuffer>} */
    this.buffers = new Map();
    /** @type {Map<number, WebGLUniformLocation>} */
    this.uniforms = new Map();
    /** @type {Map<string, number>} */
    this.uniformCache = new Map();
    this.nextProgramId = 1;
    this.nextBufferId = 1;
    this.nextUniformId = 1;
    this.quadBuffer = this._createQuadBuffer();
  }

  _createQuadBuffer() {
    const gl = this.gl;
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]),
      gl.STATIC_DRAW,
    );
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    return buf;
  }

  /**
   * Build the `env` WebAssembly import entries backed by this GL context.
   * @param {() => WebAssembly.Memory} getMemory
   */
  getImports(getMemory) {
    const gl = this.gl;
    const readStr = (ptr, len) => {
      const mem = getMemory();
      return decoder.decode(new Uint8Array(mem.buffer, ptr >>> 0, len >>> 0));
    };

    return {
      cinch_webgl_viewport: (x, y, w, h) => {
        gl.viewport(x | 0, y | 0, w | 0, h | 0);
      },
      cinch_webgl_clear_color: (r, g, b, a) => {
        gl.clearColor(r, g, b, a);
      },
      cinch_webgl_clear: (mask) => {
        gl.clear(mask >>> 0);
      },
      cinch_webgl_enable: (cap) => {
        gl.enable(cap >>> 0);
      },
      cinch_webgl_disable: (cap) => {
        gl.disable(cap >>> 0);
      },
      cinch_webgl_blend_func: (sfactor, dfactor) => {
        gl.blendFunc(sfactor >>> 0, dfactor >>> 0);
      },
      cinch_webgl_create_program: (vptr, vlen, fptr, flen) => {
        const vsrc = readStr(vptr, vlen);
        const fsrc = readStr(fptr, flen);
        const vs = gl.createShader(gl.VERTEX_SHADER);
        const fs = gl.createShader(gl.FRAGMENT_SHADER);
        if (!vs || !fs) return 0;

        gl.shaderSource(vs, vsrc);
        gl.compileShader(vs);
        if (!gl.getShaderParameter(vs, gl.COMPILE_STATUS)) {
          const log = gl.getShaderInfoLog(vs);
          gl.deleteShader(vs);
          gl.deleteShader(fs);
          throw new Error(`Vertex shader compile error:\n${log}`);
        }

        gl.shaderSource(fs, fsrc);
        gl.compileShader(fs);
        if (!gl.getShaderParameter(fs, gl.COMPILE_STATUS)) {
          const log = gl.getShaderInfoLog(fs);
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
          const log = gl.getProgramInfoLog(prog);
          gl.deleteProgram(prog);
          throw new Error(`Shader program link error:\n${log}`);
        }

        const id = this.nextProgramId++;
        this.programs.set(id, prog);
        return id;
      },
      cinch_webgl_use_program: (progId) => {
        const prog = this.programs.get(progId >>> 0) ?? null;
        gl.useProgram(prog);
      },
      cinch_webgl_get_uniform_location: (progId, ptr, len) => {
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
      cinch_webgl_uniform1f: (locId, v0) => {
        const loc = this.uniforms.get(locId | 0);
        if (loc) gl.uniform1f(loc, v0);
      },
      cinch_webgl_uniform2f: (locId, v0, v1) => {
        const loc = this.uniforms.get(locId | 0);
        if (loc) gl.uniform2f(loc, v0, v1);
      },
      cinch_webgl_uniform3f: (locId, v0, v1, v2) => {
        const loc = this.uniforms.get(locId | 0);
        if (loc) gl.uniform3f(loc, v0, v1, v2);
      },
      cinch_webgl_uniform4f: (locId, v0, v1, v2, v3) => {
        const loc = this.uniforms.get(locId | 0);
        if (loc) gl.uniform4f(loc, v0, v1, v2, v3);
      },
      cinch_webgl_uniform1i: (locId, v0) => {
        const loc = this.uniforms.get(locId | 0);
        if (loc) gl.uniform1i(loc, v0 | 0);
      },
      cinch_webgl_uniform1fv: (locId, ptr, count) => {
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
      cinch_webgl_upload_f32_buffer: (bufId, target, ptr, count, usage) => {
        const buf = this.buffers.get(bufId >>> 0);
        if (!buf) return;
        const mem = getMemory();
        const view = new Float32Array(mem.buffer, ptr >>> 0, count >>> 0);
        gl.bindBuffer(target >>> 0, buf);
        gl.bufferData(target >>> 0, view, usage >>> 0);
      },
      cinch_webgl_draw_vertex_buffer: (bufId, mode, strideFloats, a0Size, a1Size, vertCount) => {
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
      cinch_webgl_draw_arrays: (mode, first, count) => {
        gl.drawArrays(mode >>> 0, first | 0, count | 0);
      },
      cinch_webgl_canvas_width: () => this.canvas.width | 0,
      cinch_webgl_canvas_height: () => this.canvas.height | 0,
    };
  }

  /**
   * Release sketch-owned programs and buffers while keeping the GL context alive.
   */
  resetResources() {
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

  dispose() {
    this.resetResources();
    if (this.quadBuffer) {
      this.gl.deleteBuffer(this.quadBuffer);
      this.quadBuffer = null;
    }
  }
}
