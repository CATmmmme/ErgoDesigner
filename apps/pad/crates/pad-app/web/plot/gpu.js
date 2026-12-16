// WebGPU·WebGL2 백엔드. 직접 셰이더(Q-G ① — 리더 결정, 새 의존성 없음). 층마다 정점 버퍼 하나, 선은 구간별 line-strip, 산점은 삼각형.
// 셰이더 골격은 스파이크(spikes/graph/gpu.js)에서 이어받았다. 선 굵기는 1 px(GPU 선 굵기 한계) — shortcut: 굵은 선은 2D·SVG 만, 필요하면 CPU 사각형 확장으로 올린다.
import { expandPoints } from "./model.js";

const WGSL = `
struct U { scale: vec2f, offset: vec2f, color: vec4f };
@group(0) @binding(0) var<uniform> u: U;
@vertex fn vs(@location(0) p: vec2f) -> @builtin(position) vec4f { return vec4f(p * u.scale + u.offset, 0.0, 1.0); }
@fragment fn fs() -> @location(0) vec4f { return u.color; }`;

const VS = `#version 300 es
layout(location=0) in vec2 p; uniform vec2 scale; uniform vec2 offset;
void main() { gl_Position = vec4(p * scale + offset, 0.0, 1.0); }`;
const FS = `#version 300 es
precision mediump float; uniform vec4 color; out vec4 c; void main() { c = color; }`;

// 층 → 그릴 일 목록 [{ f32, uniform, mode:'line'|'tri', ranges:[[첫 정점, 정점 수]] }]
function jobs(model) {
  const out = [];
  for (const l of model.layers) {
    if (l.kind === "line") { if (l.segments.length) out.push({ f32: l.f32, uniform: l.uniform, mode: "line", ranges: l.segments, rgba: l.rgba }); }
    else {
      const tri = expandPoints(l, model.rect);
      if (tri.length) out.push({ f32: tri, uniform: new Float32Array([1, 1, 0, 0]), mode: "tri", ranges: [[0, tri.length / 2]], rgba: l.rgba });
    }
  }
  return out;
}

export class WebGpuBackend {
  name = "webgpu";
  async init(canvas) {
    if (!navigator.gpu) throw new Error("navigator.gpu 없음");
    const adapter = await navigator.gpu.requestAdapter();
    if (!adapter) throw new Error("requestAdapter 실패");
    const device = await adapter.requestDevice();
    // 계획서 8.3: 한계 확인(최대 버퍼 ≥ 64 MiB ≈ 8M 점, 텍스처 ≥ 4096) [AI 제안: 기준값]
    if (device.limits.maxBufferSize < 64 * 2 ** 20 || device.limits.maxTextureDimension2D < 4096) throw new Error("GPU 한계 부족");
    const info = adapter.info ?? {};
    this.software = !!(info.isFallbackAdapter ?? adapter.isFallbackAdapter);
    this.device = device; this.canvas = canvas;
    this.ctx = canvas.getContext("webgpu");
    if (!this.ctx) throw new Error("webgpu 컨텍스트 없음");
    this.format = navigator.gpu.getPreferredCanvasFormat();
    this.ctx.configure({ device, format: this.format, alphaMode: "premultiplied" });
    const module = device.createShaderModule({ code: WGSL });
    const mk = (topology) => device.createRenderPipeline({
      layout: "auto",
      vertex: { module, entryPoint: "vs", buffers: [{ arrayStride: 8, attributes: [{ shaderLocation: 0, offset: 0, format: "float32x2" }] }] },
      fragment: { module, entryPoint: "fs", targets: [{ format: this.format }] },
      primitive: { topology },
    });
    this.pipes = { line: mk("line-strip"), tri: mk("triangle-list") };
    device.lost.then((i) => { if (!this.destroyed) this.onlost?.(i.message); });
  }
  resize(w, h) { this.canvas.width = w; this.canvas.height = h; }
  async draw(model) {
    const { device } = this, r = model.rect, temp = [];
    const enc = device.createCommandEncoder();
    const pass = enc.beginRenderPass({ colorAttachments: [{ view: this.ctx.getCurrentTexture().createView(), loadOp: "clear", storeOp: "store", clearValue: { r: 0, g: 0, b: 0, a: 0 } }] });
    pass.setViewport(r.x, r.y, r.w, r.h, 0, 1);
    pass.setScissorRect(r.x, r.y, r.w, r.h);
    for (const j of jobs(model)) {
      const vbuf = device.createBuffer({ size: j.f32.byteLength, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });
      const ubuf = device.createBuffer({ size: 32, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
      temp.push(vbuf, ubuf);
      device.queue.writeBuffer(vbuf, 0, j.f32);
      device.queue.writeBuffer(ubuf, 0, new Float32Array([...j.uniform, ...j.rgba]));
      const pipe = this.pipes[j.mode];
      pass.setPipeline(pipe);
      pass.setBindGroup(0, device.createBindGroup({ layout: pipe.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: ubuf } }] }));
      pass.setVertexBuffer(0, vbuf);
      for (const [first, count] of j.ranges) pass.draw(count, 1, first);
    }
    pass.end();
    device.queue.submit([enc.finish()]);
    await device.queue.onSubmittedWorkDone();
    for (const b of temp) b.destroy();
  }
  destroy() { this.destroyed = true; this.device?.destroy(); }
}

export class WebGl2Backend {
  name = "webgl2";
  async init(canvas) {
    const gl = canvas.getContext("webgl2", { antialias: false, premultipliedAlpha: true });
    if (!gl) throw new Error("webgl2 컨텍스트 없음");
    this.gl = gl; this.canvas = canvas;
    canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); if (!this.destroyed) this.onlost?.("webglcontextlost"); });
    const dbg = gl.getExtension("WEBGL_debug_renderer_info");
    this.software = /swiftshader|llvmpipe|basic render|software/i.test(dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : "");
    const prog = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, VS], [gl.FRAGMENT_SHADER, FS]]) {
      const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      gl.attachShader(prog, s);
    }
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(prog));
    gl.useProgram(prog);
    this.u = { scale: gl.getUniformLocation(prog, "scale"), offset: gl.getUniformLocation(prog, "offset"), color: gl.getUniformLocation(prog, "color") };
    gl.enableVertexAttribArray(0);
  }
  resize(w, h) { this.canvas.width = w; this.canvas.height = h; }
  async draw(model) {
    const { gl, u } = this, r = model.rect;
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.disable(gl.SCISSOR_TEST);
    gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT);
    gl.enable(gl.SCISSOR_TEST);
    const y = model.height - r.y - r.h; // WebGL 은 아래가 원점
    gl.viewport(r.x, y, r.w, r.h); gl.scissor(r.x, y, r.w, r.h);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    for (const j of jobs(model)) {
      gl.bufferData(gl.ARRAY_BUFFER, j.f32, gl.STREAM_DRAW);
      gl.uniform2f(u.scale, j.uniform[0], j.uniform[1]); gl.uniform2f(u.offset, j.uniform[2], j.uniform[3]);
      gl.uniform4fv(u.color, j.rgba);
      for (const [first, count] of j.ranges) gl.drawArrays(j.mode === "line" ? gl.LINE_STRIP : gl.TRIANGLES, first, count);
    }
    gl.deleteBuffer(buf);
    gl.finish(); // GPU 완료까지 기다림
  }
  destroy() { this.destroyed = true; this.gl?.getExtension("WEBGL_lose_context")?.loseContext(); }
}
