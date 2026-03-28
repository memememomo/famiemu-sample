import init, { WasmEmulator } from "./pkg/famiemu.js";

const WIDTH = 256;
const HEIGHT = 240;
const BP_STORAGE_PREFIX = "famiemu:breakpoints:";

let running = false;
let emu = null;
let joy = 0;
let audioCtx = null;
let audioTime = 0;
let romLoaded = false;
let romBpStorageKey = null;

const statusEl = document.getElementById("status");
const canvas = document.getElementById("screen");
const ctx = canvas.getContext("2d");
const regsEl = document.getElementById("regs");
const bpsEl = document.getElementById("bps");
const memEl = document.getElementById("mem");
const traceEl = document.getElementById("trace");
const traceTextFilterEl = document.getElementById("traceTextFilter");
const tracePcFromEl = document.getElementById("tracePcFrom");
const tracePcToEl = document.getElementById("tracePcTo");

const keys = new Map([
  ["KeyZ", 0],      // A
  ["KeyX", 1],      // B
  ["ShiftLeft", 2], // Select
  ["Enter", 3],     // Start
  ["ArrowUp", 4],
  ["ArrowDown", 5],
  ["ArrowLeft", 6],
  ["ArrowRight", 7],
]);

function setKey(code, pressed) {
  const bit = keys.get(code);
  if (bit == null) return;
  if (pressed) joy |= 1 << bit;
  else joy &= ~(1 << bit);
}

window.addEventListener("keydown", (e) => setKey(e.code, true));
window.addEventListener("keyup", (e) => setKey(e.code, false));

function parseHexAddress(raw) {
  const cleaned = raw.trim().replace(/^0x/i, "");
  if (!/^[0-9a-fA-F]+$/.test(cleaned)) return null;
  const value = Number.parseInt(cleaned, 16);
  if (!Number.isInteger(value) || value < 0 || value > 0xffff) return null;
  return value;
}

function parseTraceLinePc(line) {
  const m = /^\$([0-9A-Fa-f]{4})\b/.exec(line);
  if (!m) return null;
  return Number.parseInt(m[1], 16);
}

function calcRomHashHex(bytes) {
  let h = 0x811c9dc5;
  for (const b of bytes) {
    h ^= b;
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(16).toUpperCase().padStart(8, "0");
}

function saveBreakpoints() {
  if (!romLoaded || !romBpStorageKey || !emu) return;
  try {
    localStorage.setItem(romBpStorageKey, JSON.stringify(emu.breakpoints()));
  } catch {
    // Ignore storage errors (quota/private mode).
  }
}

function restoreBreakpoints() {
  if (!romBpStorageKey || !emu) return 0;
  try {
    const raw = localStorage.getItem(romBpStorageKey);
    if (!raw) return 0;
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return 0;
    emu.clear_breakpoints();
    let count = 0;
    for (const v of parsed) {
      if (Number.isInteger(v) && v >= 0 && v <= 0xffff) {
        emu.add_breakpoint(v);
        count += 1;
      }
    }
    return count;
  } catch {
    return 0;
  }
}

function fmt8(v) {
  return v.toString(16).toUpperCase().padStart(2, "0");
}

function fmt16(v) {
  return v.toString(16).toUpperCase().padStart(4, "0");
}

function flagsString(p) {
  return `${p & 0x80 ? "N" : "n"}${p & 0x40 ? "V" : "v"}-${p & 0x10 ? "B" : "b"}${p & 0x08 ? "D" : "d"}${p & 0x04 ? "I" : "i"}${p & 0x02 ? "Z" : "z"}${p & 0x01 ? "C" : "c"}`;
}

function escapeHtml(s) {
  return s
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
}

function renderFrame() {
  const data = new Uint8ClampedArray(emu.frame_rgba());
  const image = new ImageData(data, WIDTH, HEIGHT);
  ctx.putImageData(image, 0, 0);
}

function refreshDebugPanel() {
  if (!emu || !romLoaded) {
    regsEl.textContent = "Registers: -";
    bpsEl.textContent = "Breakpoints: -";
    memEl.textContent = "Memory: -";
    traceEl.textContent = "Trace: -";
    return;
  }

  const s = emu.cpu_state();
  regsEl.textContent =
`PC=$${fmt16(s.pc)}  SP=$${fmt8(s.sp)}
A=$${fmt8(s.a)}  X=$${fmt8(s.x)}  Y=$${fmt8(s.y)}
P=$${fmt8(s.p)} (${flagsString(s.p)})
Cycles=${Math.trunc(s.cycles)}`;

  const bps = emu.breakpoints();
  const bpSet = new Set(bps);
  bpsEl.textContent = bps.length
    ? `Breakpoints:\n${bps.map((v) => `$${fmt16(v)}`).join(", ")}`
    : "Breakpoints: (none)";

  const bytes = emu.read_cpu_mem_range(s.pc, 16);
  memEl.textContent =
`Memory @ PC:
$${fmt16(s.pc)}: ${bytes.map((v) => fmt8(v)).join(" ")}`;

  const traceLines = emu.trace_lines(24);
  if (!traceLines.length) {
    traceEl.textContent = "Trace: (empty)";
  } else {
    const currentPcTag = `$${fmt16(s.pc)}`;
    const textFilter = traceTextFilterEl.value.trim().toLowerCase();
    const pcFrom = parseHexAddress(tracePcFromEl.value);
    const pcTo = parseHexAddress(tracePcToEl.value);
    const filtered = traceLines
      .map((v) => String(v))
      .filter((line) => {
        if (textFilter && !line.toLowerCase().includes(textFilter)) {
          return false;
        }
        const linePc = parseTraceLinePc(line);
        if (linePc == null) return false;
        if (pcFrom != null && linePc < pcFrom) return false;
        if (pcTo != null && linePc > pcTo) return false;
        return true;
      });

    if (!filtered.length) {
      traceEl.textContent = "Trace: (no lines match filter)";
    } else {
      const html = filtered
      .map((line) => {
        const linePc = parseTraceLinePc(line);
        const isCurrent = line.startsWith(currentPcTag);
        const isBreakpoint = linePc != null && bpSet.has(linePc);
        const prefix = isCurrent ? "&gt; " : "  ";
        let klass = "trace-line";
        if (isBreakpoint) klass += " breakpoint";
        if (isCurrent) klass += " current";
        const attr = linePc != null ? ` data-pc="${linePc}"` : "";
        return `<span class="${klass}"${attr}>${prefix}${escapeHtml(line)}</span>`;
      })
      .join("");
      traceEl.innerHTML = html;
    }
  }

  const traceEnabled = emu.trace_enabled();
  document.getElementById("traceToggle").textContent = `Trace: ${traceEnabled ? "On" : "Off"}`;
}

async function boot() {
  await init();
  emu = new WasmEmulator();

  document.getElementById("rom").addEventListener("change", async (e) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    try {
      emu.load_rom(bytes);
      romBpStorageKey = `${BP_STORAGE_PREFIX}${calcRomHashHex(bytes)}`;
      emu.set_trace_capacity(512);
      emu.set_trace_enabled(false);
      romLoaded = true;
      running = false;
      const restoredBpCount = restoreBreakpoints();
      renderFrame();
      refreshDebugPanel();
      statusEl.textContent = `Loaded: ${file.name} (restored BP: ${restoredBpCount})`;
    } catch (err) {
      romLoaded = false;
      romBpStorageKey = null;
      statusEl.textContent = `ROM load failed: ${err}`;
    }
  });

  document.getElementById("start").addEventListener("click", () => {
    if (!romLoaded) return;
    if (running) return;
    ensureAudio();
    if (audioCtx?.state === "suspended") audioCtx.resume();
    running = true;
    loop();
  });

  document.getElementById("pause").addEventListener("click", () => {
    running = false;
    refreshDebugPanel();
  });

  document.getElementById("step").addEventListener("click", () => {
    if (!romLoaded) return;
    running = false;
    try {
      emu.set_joy1_state(joy);
      emu.step_instruction();
      renderFrame();
      refreshDebugPanel();
      statusEl.textContent = "Stepped 1 instruction";
    } catch (err) {
      statusEl.textContent = `Step error: ${err}`;
    }
  });

  document.getElementById("runUntil").addEventListener("click", () => {
    if (!romLoaded) return;
    running = false;
    const maxSteps = Number.parseInt(document.getElementById("maxSteps").value, 10) || 50000;
    try {
      emu.set_joy1_state(joy);
      const hit = emu.run_until_breakpoint(maxSteps);
      renderFrame();
      refreshDebugPanel();
      if (hit >= 0) {
        statusEl.textContent = `Breakpoint hit at $${fmt16(hit)}`;
      } else {
        statusEl.textContent = `No breakpoint hit in ${maxSteps} steps`;
      }
    } catch (err) {
      statusEl.textContent = `Run-until error: ${err}`;
    }
  });

  document.getElementById("bpAdd").addEventListener("click", () => {
    if (!romLoaded) return;
    const addr = parseHexAddress(document.getElementById("bpAddr").value);
    if (addr == null) {
      statusEl.textContent = "Invalid breakpoint address";
      return;
    }
    emu.add_breakpoint(addr);
    saveBreakpoints();
    refreshDebugPanel();
    statusEl.textContent = `Added BP $${fmt16(addr)}`;
  });

  document.getElementById("bpRemove").addEventListener("click", () => {
    if (!romLoaded) return;
    const addr = parseHexAddress(document.getElementById("bpAddr").value);
    if (addr == null) {
      statusEl.textContent = "Invalid breakpoint address";
      return;
    }
    emu.remove_breakpoint(addr);
    saveBreakpoints();
    refreshDebugPanel();
    statusEl.textContent = `Removed BP $${fmt16(addr)}`;
  });

  document.getElementById("bpClear").addEventListener("click", () => {
    if (!romLoaded) return;
    emu.clear_breakpoints();
    saveBreakpoints();
    refreshDebugPanel();
    statusEl.textContent = "Cleared all breakpoints";
  });

  document.getElementById("traceToggle").addEventListener("click", () => {
    if (!romLoaded) return;
    const enabled = emu.trace_enabled();
    emu.set_trace_enabled(!enabled);
    refreshDebugPanel();
    statusEl.textContent = `Trace ${!enabled ? "enabled" : "disabled"}`;
  });

  document.getElementById("traceClear").addEventListener("click", () => {
    if (!romLoaded) return;
    emu.clear_trace();
    refreshDebugPanel();
    statusEl.textContent = "Trace cleared";
  });

  document.getElementById("traceFilterClear").addEventListener("click", () => {
    traceTextFilterEl.value = "";
    tracePcFromEl.value = "";
    tracePcToEl.value = "";
    refreshDebugPanel();
    statusEl.textContent = "Trace filter cleared";
  });

  const onTraceFilterInput = () => {
    if (!romLoaded) return;
    refreshDebugPanel();
  };
  traceTextFilterEl.addEventListener("input", onTraceFilterInput);
  tracePcFromEl.addEventListener("input", onTraceFilterInput);
  tracePcToEl.addEventListener("input", onTraceFilterInput);

  traceEl.addEventListener("click", (e) => {
    if (!romLoaded) return;
    const row = e.target.closest(".trace-line");
    if (!row) return;
    const pcRaw = row.getAttribute("data-pc");
    if (pcRaw == null) return;
    const pc = Number.parseInt(pcRaw, 10);
    if (!Number.isInteger(pc) || pc < 0 || pc > 0xffff) return;

    const hasBp = emu.breakpoints().includes(pc);
    if (hasBp) {
      emu.remove_breakpoint(pc);
      statusEl.textContent = `Removed BP $${fmt16(pc)} (from trace)`;
    } else {
      emu.add_breakpoint(pc);
      statusEl.textContent = `Added BP $${fmt16(pc)} (from trace)`;
    }
    saveBreakpoints();
    refreshDebugPanel();
  });

  refreshDebugPanel();
}

function loop() {
  if (!running || !romLoaded) return;
  try {
    emu.set_joy1_state(joy);
    emu.step_frame();
    renderFrame();
    queueAudio(emu.take_audio_samples());
    const pc = emu.cpu_state().pc;
    if (emu.breakpoints().includes(pc)) {
      running = false;
      statusEl.textContent = `Breakpoint hit at $${fmt16(pc)}`;
      refreshDebugPanel();
      return;
    }
    statusEl.textContent = `Running | Buttons: 0x${joy.toString(16).padStart(2, "0")}`;
  } catch (err) {
    statusEl.textContent = `Runtime error: ${err}`;
    running = false;
  }
  refreshDebugPanel();
  requestAnimationFrame(loop);
}

function ensureAudio() {
  if (audioCtx) return;
  audioCtx = new AudioContext({ sampleRate: 44100 });
  audioTime = audioCtx.currentTime;
}

function queueAudio(samples) {
  if (!audioCtx || samples.length === 0) return;
  const data = new Float32Array(samples);
  const buffer = audioCtx.createBuffer(1, data.length, audioCtx.sampleRate);
  buffer.copyToChannel(data, 0);

  const src = audioCtx.createBufferSource();
  src.buffer = buffer;
  src.connect(audioCtx.destination);

  if (audioTime < audioCtx.currentTime) {
    audioTime = audioCtx.currentTime + 0.01;
  }
  src.start(audioTime);
  audioTime += buffer.duration;
}

boot().catch((e) => {
  statusEl.textContent = `WASM init failed: ${e}`;
});
