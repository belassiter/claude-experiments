<script>
  import { onMount, onDestroy } from 'svelte';
  import { renderAbc } from 'abcjs';
  import init, { get_spectrum, find_fundamental } from './pkg/frequency_analyzer.js';

  const FFT_SIZE     = 8192;
  const DECAY        = 0.88;
  const SILENCE      = 0.01;
  const Y_DECAY      = 0.997;

  // All selectable boundary frequencies (one per octave).
  const FREQ_OPTIONS = [16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192];

  let minFreq = 32;
  let maxFreq = 2048;

  // Derived from the current range — update automatically when min/max change.
  $: logRange     = Math.log2(maxFreq / minFreq);
  $: octaveLabels = FREQ_OPTIONS.filter(f => f >= minFreq && f <= maxFreq);
  const NOTE_NAMES    = ['C','C#','D','D#','E','F','F#','G','G#','A','A#','B'];

  function hzToNoteName(hz) {
    const midi = Math.round(12 * Math.log2(hz / 440) + 69);
    return NOTE_NAMES[((midi % 12) + 12) % 12] + (Math.floor(midi / 12) - 1);
  }

  // Intonation hue: 0° (red) = 50 cents off, 120° (green) = perfect.
  function intonationHue(hz) {
    const semitones = 12 * Math.log2(hz / 440);
    const cents     = Math.abs(semitones - Math.round(semitones)) * 100;
    return 120 * (1 - Math.min(cents / 50, 1));
  }

  // ── ABC notation helpers ───────────────────────────────────────────────────

  // Convert a MIDI note number to an ABC pitch string.
  // Uses sharps for accidentals. A4 = MIDI 69 = 'A'.
  function midiToABCNote(midi) {
    const SHARP_NAMES = ['C','^C','D','^D','E','F','^F','G','^G','A','^A','B'];
    const noteInOctave = midi % 12;
    const midiOctave   = Math.floor(midi / 12) - 1; // C4 → octave 4

    let name = SHARP_NAMES[noteInOctave];
    if (midiOctave >= 5) {
      // C5 and above: lowercase letter + apostrophes for each octave above 5.
      name = name.replace(/[A-G]/, c => c.toLowerCase());
      name += "'".repeat(midiOctave - 5);
    } else {
      // C4 and below: uppercase + commas for each octave below 4.
      name += ','.repeat(Math.max(0, 4 - midiOctave));
    }
    return name;
  }

  // Build an ABC notation string for the detected overtone series.
  // Notes at or above middle C go on the treble staff; below go on the bass.
  function buildABCString(pitch, mags, sampleRate) {
    if (!pitch || pitch <= 0 || !mags) return null;

    const N = mags.length * 2;

    // Threshold: only include overtones with amplitude ≥ 8 % of the peak.
    let maxAmp = 0;
    for (let i = 0; i < mags.length; i++) if (mags[i] > maxAmp) maxAmp = mags[i];
    const threshold = maxAmp * 0.08;

    const treble = []; // MIDI >= 60 (middle C and above → treble staff)
    const bass   = []; // MIDI <  60 (below middle C       → bass staff)

    for (let h = 1; pitch * h <= maxFreq * 1.05; h++) {
      const freq = pitch * h;
      const bin  = Math.min(Math.round(freq * N / sampleRate), mags.length - 1);
      if (mags[bin] < threshold) continue;

      const midi = Math.round(12 * Math.log2(freq / 440) + 69);
      if (midi < 24 || midi > 100) continue; // C1–E7

      if (midi >= 60) treble.push(midi);
      else            bass.push(midi);
    }

    if (treble.length === 0 && bass.length === 0) return null;

    const chord = notes =>
      notes.length > 0 ? `[${notes.map(midiToABCNote).join('')}]` : 'z';

    return [
      'X:1',
      'M:none',
      'L:1',
      'K:C',
      '%%score {T B}',
      'V:T clef=treble name="" subname=""',
      'V:B clef=bass   name="" subname=""',
      `[V:T] ${chord(treble)} |]`,
      `[V:B] ${chord(bass)}   |]`,
    ].join('\n');
  }

  // ── Component state ────────────────────────────────────────────────────────

  let canvas;
  let notationDiv;
  let listening = false;
  let error     = null;
  let wasmReady = false;
  let pitch     = 0;

  let audioContext = null;
  let analyserNode = null;
  let stream       = null;
  let rafId        = null;
  let smoothed     = null;
  let yRef         = 0.01;
  let lastABC      = null;

  init()
    .then(() => { wasmReady = true; })
    .catch(e => { error = 'Failed to load WASM module: ' + e.message; });

  onMount(() => drawIdle());
  onDestroy(stopListening);

  // ── Audio control ──────────────────────────────────────────────────────────

  async function startListening() {
    if (!wasmReady) { error = 'WASM module not ready yet.'; return; }
    error = null;
    try {
      stream       = await navigator.mediaDevices.getUserMedia({ audio: true, video: false });
      audioContext = new AudioContext();
      analyserNode = audioContext.createAnalyser();
      analyserNode.fftSize = FFT_SIZE;
      audioContext.createMediaStreamSource(stream).connect(analyserNode);
      listening = true;
      rafId = requestAnimationFrame(animate);
    } catch (e) {
      error = e.message;
    }
  }

  function stopListening() {
    if (rafId !== null) { cancelAnimationFrame(rafId); rafId = null; }
    stream?.getTracks().forEach(t => t.stop());
    audioContext?.close();
    stream = audioContext = analyserNode = smoothed = null;
    listening = false;
    pitch = 0;
    yRef  = 0.01;
    lastABC = null;
    if (notationDiv) notationDiv.innerHTML = '';
    if (canvas) drawIdle();
  }

  // ── Animation loop ─────────────────────────────────────────────────────────

  function animate() {
    const samples = new Float32Array(FFT_SIZE);
    analyserNode.getFloatTimeDomainData(samples);

    let sumSq = 0;
    for (let i = 0; i < samples.length; i++) sumSq += samples[i] * samples[i];
    const rms = Math.sqrt(sumSq / samples.length);

    const mags = get_spectrum(samples);
    pitch = rms > SILENCE ? find_fundamental(mags, audioContext.sampleRate) : 0;

    if (!smoothed || smoothed.length !== mags.length) {
      smoothed = new Float32Array(mags.length);
    }
    for (let i = 0; i < smoothed.length; i++) {
      smoothed[i] = Math.max(mags[i], smoothed[i] * DECAY);
    }

    let peak = 0;
    for (let i = 0; i < smoothed.length; i++) if (smoothed[i] > peak) peak = smoothed[i];
    yRef = Math.max(peak, yRef * Y_DECAY);
    const yScale = yRef > 0.001 ? 0.88 / yRef : 1.0;

    draw(smoothed, audioContext.sampleRate, yScale);
    updateNotation();
    rafId = requestAnimationFrame(animate);
  }

  // ── Staff notation ─────────────────────────────────────────────────────────

  function updateNotation() {
    if (!notationDiv || !smoothed || !audioContext) return;
    if (pitch <= 0) return; // Hold the last rendering during brief silences.

    const abc = buildABCString(pitch, smoothed, audioContext.sampleRate);
    if (!abc || abc === lastABC) return;
    lastABC = abc;

    renderAbc(notationDiv, abc, {
      staffwidth:    190,
      scale:         1.3,
      paddingtop:    20,
      paddingbottom: 20,
      paddingleft:   15,
      paddingright:  15,
      oneSvgPerLine: false,
    });
  }

  // ── Canvas helpers ─────────────────────────────────────────────────────────

  function freqToX(freq, W) {
    return W * Math.log2(Math.max(freq, minFreq) / minFreq) / logRange;
  }

  function xToFreq(x, W) {
    return minFreq * Math.pow(2, (x / W) * logRange);
  }

  function drawGrid(ctx, W, H, plotH) {
    ctx.lineWidth = 1;
    for (const frac of [0.25, 0.5, 0.75, 1.0]) {
      const y = Math.round(plotH * (1 - frac)) + 0.5;
      ctx.strokeStyle = frac === 1.0 ? '#2a2a2a' : '#1c1c1c';
      ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(W, y); ctx.stroke();
    }
    ctx.font = '11px monospace';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'alphabetic';
    for (const f of octaveLabels) {
      const x = Math.round(freqToX(f, W)) + 0.5;
      ctx.strokeStyle = '#222';
      ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, plotH); ctx.stroke();
      ctx.fillStyle = '#4a4a4a';
      ctx.fillText(f >= 1000 ? `${f / 1000}k` : String(f), x, H - 5);
    }
  }

  function draw(mags, sampleRate, yScale) {
    const ctx     = canvas.getContext('2d');
    const W       = canvas.width;
    const H       = canvas.height;
    const LABEL_H = 20;
    const plotH   = H - LABEL_H;
    const N       = mags.length * 2;

    ctx.fillStyle = '#0a0a0a';
    ctx.fillRect(0, 0, W, H);
    drawGrid(ctx, W, H, plotH);

    // Precompute intonation hue per harmonic bin (O(harmonics), not O(pixels)).
    const harmHueByBin = new Map();
    if (pitch > 0) {
      for (let h = 1; pitch * h <= maxFreq * 1.02; h++) {
        const bin = Math.round(pitch * h * N / sampleRate);
        if (bin < mags.length) harmHueByBin.set(bin, intonationHue(pitch * h));
      }
    }

    // ── Spectrum bars ───────────────────────────────────────────────────────
    for (let x = 0; x < W; x++) {
      const freq = xToFreq(x, W);
      const bin  = Math.min(Math.round(freq * N / sampleRate), mags.length - 1);
      const amp  = Math.min(mags[bin] * yScale, 1.0);
      if (amp < 0.002) continue;

      const barH = amp * plotH;
      const hue  = harmHueByBin.get(bin);
      ctx.fillStyle = hue !== undefined
        ? `hsl(${hue}, 100%, ${20 + amp * 42}%)`
        : `hsl(${160 - amp * 25}, 30%, ${12 + amp * 22}%)`;
      ctx.fillRect(x, plotH - barH, 1, barH);
    }

    // ── Fundamental frequency vertical line ─────────────────────────────────
    if (pitch > 0 && pitch >= minFreq && pitch <= maxFreq) {
      const x = Math.round(freqToX(pitch, W)) + 0.5;
      ctx.strokeStyle = 'rgba(255, 255, 255, 0.35)';
      ctx.lineWidth   = 1;
      ctx.beginPath(); ctx.moveTo(x, 0); ctx.lineTo(x, plotH); ctx.stroke();
    }

    // ── Note names above each overtone ──────────────────────────────────────
    if (pitch > 0) {
      ctx.font         = '14px monospace';
      ctx.textAlign    = 'center';
      ctx.textBaseline = 'bottom';

      let lastLabelRight = -Infinity;

      for (let h = 1; pitch * h <= maxFreq * 1.02; h++) {
        const freq = pitch * h;
        if (freq < minFreq) continue;

        const x   = freqToX(freq, W);
        const bin = Math.min(Math.round(freq * N / sampleRate), mags.length - 1);
        const amp = mags[bin] * yScale;
        if (amp < 0.08) continue;

        const label     = hzToNoteName(freq);
        const halfWidth = ctx.measureText(label).width / 2 + 2;
        if (x - halfWidth < lastLabelRight + 4) continue;
        lastLabelRight = x + halfWidth;

        const barH  = Math.min(amp, 1.0) * plotH;
        const labelY = Math.max(plotH - barH - 4, 16);
        const hue    = intonationHue(freq);
        ctx.fillStyle = h === 1
          ? `hsla(${hue}, 100%, 75%, 0.95)`
          : `hsla(${hue}, 100%, 62%, 0.85)`;
        ctx.fillText(label, x, labelY);
      }
    }
  }

  function drawIdle() {
    const ctx = canvas.getContext('2d');
    const W   = canvas.width;
    const H   = canvas.height;
    ctx.fillStyle = '#0a0a0a';
    ctx.fillRect(0, 0, W, H);
    drawGrid(ctx, W, H, H - 20);
  }

  $: noteName = pitch > 0 ? hzToNoteName(pitch) : null;
</script>

<main>
  <h1>Frequency Analyzer</h1>

  <div class="range-controls">
    <label>
      Min
      <select bind:value={minFreq}>
        {#each FREQ_OPTIONS.filter(f => f < maxFreq) as f}
          <option value={f}>{f >= 1000 ? `${f / 1000}k` : f} Hz</option>
        {/each}
      </select>
    </label>
    <span class="range-sep">–</span>
    <label>
      Max
      <select bind:value={maxFreq}>
        {#each FREQ_OPTIONS.filter(f => f > minFreq) as f}
          <option value={f}>{f >= 1000 ? `${f / 1000}k` : f} Hz</option>
        {/each}
      </select>
    </label>
  </div>

  <div class="analyzer-row">

    <!-- Spectrum plot -->
    <div class="plot-wrapper">
      <canvas bind:this={canvas} width="1024" height="320"></canvas>
    </div>

    <!-- Grand staff notation -->
    <div class="notation-wrapper" bind:this={notationDiv}></div>

  </div>

  <div class="pitch-display">
    {#if noteName}
      <span class="note">{noteName}</span>
      <span class="hz">{pitch.toFixed(1)} Hz</span>
    {:else}
      <span class="note muted">{listening ? 'no signal' : '—'}</span>
    {/if}
  </div>

  {#if error}
    <p class="error">{error}</p>
  {/if}

  <button class:stop={listening} on:click={listening ? stopListening : startListening}>
    {listening ? 'Stop' : 'Start Listening'}
  </button>
</main>

<style>
  main {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 100vh;
    gap: 1.5rem;
    font-family: 'Courier New', Courier, monospace;
    background: #0f0f0f;
    color: #e0e0e0;
    padding: 2rem 1rem;
    box-sizing: border-box;
  }

  h1 {
    font-size: 1rem;
    letter-spacing: 0.4em;
    text-transform: uppercase;
    color: #555;
    margin: 0;
  }

  /* ── Plot + staff side-by-side row ────────────────────────────────────── */

  .analyzer-row {
    display: flex;
    flex-direction: row;
    gap: 12px;
    width: 100%;
    max-width: 1300px;
    align-items: stretch;
  }

  .plot-wrapper {
    flex: 1;
    min-width: 0;
    border: 1px solid #222;
    border-radius: 6px;
    overflow: hidden;
  }

  canvas {
    display: block;
    width: 100%;
  }

  /* The notation panel sits beside the canvas. align-items:stretch on the
     parent row makes it fill the same height as the plot. The staff SVG is
     then centred vertically with justify-content:center. */
  .notation-wrapper {
    width: 240px;
    flex-shrink: 0;
    background: #ffffff;
    color: black;
    border: 1px solid #888;
    border-radius: 6px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 0;
    overflow: hidden;
  }

  /* Let abcjs's SVG fill the panel width; height is intrinsic.
     flex-shrink:0 stops the SVG from being squashed when the wrapper is
     taller than the SVG's own content height. */
  .notation-wrapper :global(svg) {
    display: block;
    width: 100%;
    height: auto;
    flex-shrink: 0;
  }

  /* ── Pitch readout ────────────────────────────────────────────────────── */

  .pitch-display {
    display: flex;
    align-items: baseline;
    gap: 1rem;
    background: #141414;
    border: 1px solid #222;
    border-radius: 8px;
    padding: 0.75rem 2rem;
    min-width: 260px;
    justify-content: center;
  }

  .note {
    font-size: 2.8rem;
    font-weight: bold;
    color: #00ff88;
    line-height: 1;
    letter-spacing: 0.04em;
    min-width: 3.5ch;
    text-align: center;
  }

  .note.muted { color: #333; font-size: 2rem; }

  .hz {
    font-size: 1.1rem;
    color: #888;
    letter-spacing: 0.05em;
  }

  /* ── Range controls ───────────────────────────────────────────────────── */

  .range-controls {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    font-size: 0.8rem;
    color: #666;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  .range-controls label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .range-controls select {
    background: #1a1a1a;
    color: #aaa;
    border: 1px solid #333;
    border-radius: 4px;
    padding: 0.25rem 0.4rem;
    font-family: inherit;
    font-size: 0.8rem;
    cursor: pointer;
    appearance: none;
    -webkit-appearance: none;
  }

  .range-controls select:hover { border-color: #555; }
  .range-controls select:focus { outline: none; border-color: #00ff88; }

  .range-sep {
    color: #444;
    font-size: 1rem;
  }

  /* ── Controls ─────────────────────────────────────────────────────────── */

  button {
    background: #00ff88;
    color: #0a0a0a;
    border: none;
    border-radius: 6px;
    padding: 0.75rem 2.5rem;
    font-family: inherit;
    font-size: 0.9rem;
    font-weight: bold;
    letter-spacing: 0.15em;
    text-transform: uppercase;
    cursor: pointer;
    transition: background 0.15s, transform 0.1s;
  }

  button:hover  { background: #00e07a; }
  button:active { transform: scale(0.97); }
  button.stop       { background: #333; color: #aaa; }
  button.stop:hover { background: #444; }

  .error {
    color: #ff5555;
    background: #2a0000;
    border: 1px solid #550000;
    border-radius: 6px;
    padding: 0.5rem 1rem;
    font-size: 0.85rem;
    max-width: 480px;
    text-align: center;
  }
</style>
