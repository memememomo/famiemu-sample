/**
 * ステップ07: Web と Canvas
 * mini 版は ROM 選択 → Start で 1 フレームずつ step_frame し、Canvas に描画するだけ。
 */
import init, { WasmEmulator } from "./pkg/famiemu_mini.js";

const WIDTH = 256;
const HEIGHT = 240;
const FRAME_BYTES = WIDTH * HEIGHT * 4;
/** APU が生成するサンプルの想定レート（Rust `apu.rs` の SAMPLE_RATE と一致） */
const APU_SAMPLE_RATE = 44100;

const JOY = {
  A: 0,
  B: 1,
  Select: 2,
  Start: 3,
  Up: 4,
  Down: 5,
  Left: 6,
  Right: 7,
};
const KEY_MAP = [
  ["KeyZ", JOY.A],
  ["KeyX", JOY.B],
  ["ShiftLeft", JOY.Select],
  ["Enter", JOY.Start],
  ["ArrowUp", JOY.Up],
  ["ArrowDown", JOY.Down],
  ["ArrowLeft", JOY.Left],
  ["ArrowRight", JOY.Right],
];

let running = false;
let emu = null;
let memory = null;
let romLoaded = false;
let joyState = 0;
let audioCtx = null;
/** @type {GainNode | null} */
let audioGain = null;
let audioTime = 0;
/** @type {ImageData | null} */
let imageDataCache = null;

const statusEl = document.getElementById("status");
const canvas = document.getElementById("screen");
const ctx = canvas.getContext("2d", { alpha: false });

function setKey(code, pressed) {
  const entry = KEY_MAP.find(([c]) => c === code);
  if (!entry) return;
  const bit = entry[1];
  if (pressed) joyState |= 1 << bit;
  else joyState &= ~(1 << bit);
}

function renderFrame() {
  if (!emu || !memory) return;
  const ptr = emu.frame_buffer_ptr();
  const len = emu.frame_buffer_len();
  if (len !== FRAME_BYTES) return;
  const buf = new Uint8ClampedArray(memory.buffer, ptr, len);
  if (!imageDataCache) {
    imageDataCache = ctx.createImageData(WIDTH, HEIGHT);
  }
  imageDataCache.data.set(buf);
  ctx.putImageData(imageDataCache, 0, 0);
}

function loop() {
  if (!running || !emu || !romLoaded) return;
  try {
    emu.set_joy_state(joyState);
    emu.step_frame();
    renderFrame();
    queueAudio(emu.take_audio_samples());
  } catch (err) {
    statusEl.textContent = `Error: ${err}`;
    running = false;
    return;
  }
  requestAnimationFrame(loop);
}

function ensureAudio() {
  if (audioCtx) return;
  audioCtx = new AudioContext({ sampleRate: APU_SAMPLE_RATE });
  audioGain = audioCtx.createGain();
  audioGain.gain.value = 2.5;
  audioGain.connect(audioCtx.destination);
  audioTime = audioCtx.currentTime;
}

/**
 * APU 想定レートから AudioContext の実サンプルレートへ線形補間
 * （Safari 等が 44100 を拒否して 48000 になる場合の無音・変調を防ぐ）
 */
function resampleLinear(input, fromRate, toRate) {
  if (fromRate === toRate || input.length === 0) return input;
  const ratio = toRate / fromRate;
  const outLen = Math.max(1, Math.round(input.length * ratio));
  const out = new Float32Array(outLen);
  for (let i = 0; i < outLen; i++) {
    const srcPos = i / ratio;
    const j = Math.floor(srcPos);
    const f = srcPos - j;
    const a = input[j] ?? 0;
    const b = input[j + 1] ?? a;
    out[i] = a + (b - a) * f;
  }
  return out;
}

function queueAudio(samples) {
  if (!audioCtx || !audioGain || samples.length === 0) return;

  let data = new Float32Array(samples);
  const ctxRate = audioCtx.sampleRate;
  if (Math.abs(ctxRate - APU_SAMPLE_RATE) > 0.5) {
    data = resampleLinear(data, APU_SAMPLE_RATE, ctxRate);
  }

  const buffer = audioCtx.createBuffer(1, data.length, ctxRate);
  buffer.copyToChannel(data, 0);
  const src = audioCtx.createBufferSource();
  src.buffer = buffer;
  src.connect(audioGain);

  const now = audioCtx.currentTime;
  if (audioTime < now) {
    audioTime = now + 0.02;
  }
  src.start(audioTime);
  audioTime += buffer.duration;

  // 遅延が積みすぎないようにクリップ（古いスケジュールは捨てる）
  if (audioTime > now + 0.35) {
    audioTime = now + 0.02;
  }
}

async function boot() {
  const exports = await init();
  memory = exports.memory;

  document.getElementById("rom").addEventListener("change", async (e) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    try {
      emu = new WasmEmulator(bytes);
      romLoaded = true;
      running = false;
      renderFrame();
      statusEl.textContent = `Loaded: ${file.name} — Start で実行`;
    } catch (err) {
      romLoaded = false;
      emu = null;
      statusEl.textContent = `ROM 読み込み失敗: ${err}`;
    }
  });

  document.getElementById("start").addEventListener("click", async () => {
    if (!romLoaded || !emu) return;
    ensureAudio();
    if (audioCtx.state === "suspended") {
      await audioCtx.resume();
    }
    running = true;
    audioTime = audioCtx.currentTime + 0.02;
    loop();
    statusEl.textContent = "Running...";
  });

  document.getElementById("stop").addEventListener("click", () => {
    running = false;
    statusEl.textContent = "Stopped";
  });
}

window.addEventListener("keydown", (e) => setKey(e.code, true));
window.addEventListener("keyup", (e) => setKey(e.code, false));

boot().catch((e) => {
  statusEl.textContent = `WASM init failed: ${e}`;
});
