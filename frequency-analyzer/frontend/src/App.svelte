<script>
  import { onMount, onDestroy } from 'svelte';
  import AnalyzerWorker from './dsp.worker.js?worker';
  import { centsToY } from './utils.js';

  // Removed static FFT_SIZE: const FFT_SIZE = 32768;
  const SCROLL_SPEED_PX_PER_SEC = 240;
  const BINS_PER_OCTAVE = 1200;

  let canvas;
  let canvasWidth = 1024;
  let listening = false;
  let error = null;
  let workerReady = false;

  let audioContext = null;
  let analyserNode = null;
  let stream = null;
  let rafId = null;

  // DSP Worker State
  let dspWorker = null;
  let activeProcessing = false;

  // Smoothing Buffer State
  let displayChromagram = new Float32Array(BINS_PER_OCTAVE);
  let targetChromagram = new Float32Array(BINS_PER_OCTAVE);

  // Settings - Visualization
  let smoothing = 0.30; // Temporal display easing
  $: smoothingMs = smoothing === 0 ? 0 : Math.round((1000 / 60) / -Math.log(smoothing));
  
  let noiseFloor = 0.005;
  let blackLevel = 0.0;
  let sensitivity = 10.0;
  let gamma = 1.0;
  let agcEnabled = true;
  let agcRelease = 2000;

  // Settings - DSP Algorithms
  let fftSizeExponent = 10; // 12=4096, 13=8192, 14=16384, 15=32768
  $: fftSize = Math.pow(2, fftSizeExponent);
  $: if (analyserNode && analyserNode.fftSize !== fftSize) {
    try { analyserNode.fftSize = fftSize; } catch(e) { console.warn(e); }
  }

  let hpsEnabled = true;
  let azpEnabled = true;
  let parabolicInterpolation = true;
  let hpsHarmonics = 6;
  let hpsFalloff = 1.0;
  let spectralGate = 0.0;
  let gaussianFocus = 1.4;
  let aWeighting = true;
  let peakPicking = true;
  let magExponent = 1.1;
  let blackmanHarris = true;
  
  let currentPeak = 0.05;

  let scrollMultiplier = 1.0;
  let lastTimeMs = 0;
  let scrollFraction = 0;
  
  // Realtime intensity (0.0 to 1.0)
  let micIntensity = 0;

  // Test Audio State
  const testAudioFiles = ['spring.wav', 'misty.wav', 'Misty - bass clarinets.wav'];
  let selectedTestAudio = testAudioFiles[0];
  let isTestAudioPlaying = false;
  let audioElement = null;
  let audioSourceNode = null;
  
  // Realtime performance metrics
  let lastStatTime = performance.now();
  let framesThisSec = 0;
  let workersThisSec = 0;
  let displayFps = 0;
  let analysisFps = 0;
  
  // DSP load smoothing (10 Hz update)
  let dspTimeSum = 0;
  let dspTimeCount = 0;
  let displayDspTimeMs = 0;
  let lastDspStatTime = performance.now();

  const NOTE_NAMES = ['C','C#','D','Eb','E','F','F#','G','G#','A','Bb','B'];

  onMount(() => { 
    if (canvas) canvas.width = canvasWidth;
    drawBackgroundGrid(); 
    
    // Initialize Web Worker for decoupled DSP
    dspWorker = new AnalyzerWorker();
    dspWorker.onmessage = (e) => {
      if (e.data.type === 'READY') {
        workerReady = true;
      } else if (e.data.type === 'RESULT') {
        activeProcessing = false;
        targetChromagram = e.data.chromagram;
        dspTimeSum += e.data.computeTimeMs;
        dspTimeCount++;
        workersThisSec++;
      }
    };
    dspWorker.postMessage({ type: 'INIT' });
  });
  
  onDestroy(() => {
    stopListening();
    if (dspWorker) dspWorker.terminate();
  });

  $: if (canvas && canvasWidth) {
    canvas.width = canvasWidth;
    drawBackgroundGrid();
  }

  async function startListening() {
    if (isTestAudioPlaying) stopTestAudio();
    if (!workerReady) return;
    error = null;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true, video: false });
      audioContext = new AudioContext({ sampleRate: 48000 });
      analyserNode = audioContext.createAnalyser();
      analyserNode.fftSize = Math.pow(2, fftSizeExponent); // Use sliding window
      audioContext.createMediaStreamSource(stream).connect(analyserNode);
      listening = true;
      lastTimeMs = performance.now();
      displayChromagram.fill(0);
      targetChromagram.fill(0);
      drawBackgroundGrid(); // ensure clean slate
      rafId = requestAnimationFrame(animate);
    } catch (e) { error = e.message; }
  }

  function stopListening() {
    if (rafId !== null) cancelAnimationFrame(rafId);
    stream?.getTracks().forEach(t => t.stop());
    audioContext?.close();
    stream = audioContext = analyserNode = rafId = null;
    listening = false;
    micIntensity = 0;
  }

  async function startTestAudio() {
    if (listening) stopListening();
    if (!workerReady) return;
    error = null;
    try {
      if (!audioElement) {
        audioElement = new Audio();
        audioElement.loop = true;
      }
      audioElement.src = selectedTestAudio;
      
      audioContext = new AudioContext({ sampleRate: 48000 });
      analyserNode = audioContext.createAnalyser();
      analyserNode.fftSize = Math.pow(2, fftSizeExponent);
      
      audioSourceNode = audioContext.createMediaElementSource(audioElement);
      audioSourceNode.connect(analyserNode);
      audioSourceNode.connect(audioContext.destination);

      await audioElement.play();
      isTestAudioPlaying = true;
      
      lastTimeMs = performance.now();
      displayChromagram.fill(0);
      targetChromagram.fill(0);
      drawBackgroundGrid(); // ensure clean slate
      rafId = requestAnimationFrame(animate);
    } catch (e) { error = e.message; }
  }

  function stopTestAudio() {
    if (rafId !== null) cancelAnimationFrame(rafId);
    if (audioElement) {
      audioElement.pause();
      audioElement.removeAttribute('src');
      audioElement.load();
      audioElement = null;
    }
    audioSourceNode?.disconnect();
    audioSourceNode = null;
    audioContext?.close();
    audioContext = analyserNode = rafId = null;
    isTestAudioPlaying = false;
    micIntensity = 0;
  }

  function drawBackgroundGrid() {
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    const { width: W, height: H } = canvas;
    ctx.fillStyle = '#000000';
    ctx.fillRect(0, 0, W, H);

    ctx.strokeStyle = '#333333';
    ctx.lineWidth = 1;
    
    for (let semitone = 0; semitone < 12; semitone++) {
      const cents = semitone * 100;
      const y = Math.round(centsToY(cents, H)) + 0.5;
      ctx.beginPath(); ctx.moveTo(0, y); ctx.lineTo(W, y); ctx.stroke();
    }
  }

  function animate(timeMs) {
    if (!listening && !isTestAudioPlaying) return;

    // Stats tracking
    framesThisSec++;
    if (timeMs - lastStatTime >= 1000) {
      displayFps = Math.round((framesThisSec * 1000) / (timeMs - lastStatTime));
      analysisFps = Math.round((workersThisSec * 1000) / (timeMs - lastStatTime));
      framesThisSec = 0;
      workersThisSec = 0;
      lastStatTime = timeMs;
    }

    if (timeMs - lastDspStatTime >= 100) {
      if (dspTimeCount > 0) {
        displayDspTimeMs = dspTimeSum / dspTimeCount;
        dspTimeSum = 0;
        dspTimeCount = 0;
      }
      lastDspStatTime = timeMs;
    }

    const dt = (timeMs - lastTimeMs) / 1000.0;
    lastTimeMs = timeMs;
    const safeDt = Math.min(dt, 0.1);
    scrollFraction += safeDt * SCROLL_SPEED_PX_PER_SEC * scrollMultiplier;

    // Send async DSP request if worker is free
    if (!activeProcessing && analyserNode) {
      const samples = new Float32Array(analyserNode.fftSize);
      analyserNode.getFloatTimeDomainData(samples);

      // Calculate intensity for main thread meter cheaply
      let sumSquares = 0;
      for (let i=0; i<samples.length; i+=16) sumSquares += samples[i]*samples[i];
      let rms = Math.sqrt(sumSquares / (samples.length/16));
      micIntensity = Math.min(1.0, rms * 10.0);

      activeProcessing = true;
      dspWorker.postMessage({
        type: 'PROCESS',
        samples,
        sampleRate: audioContext.sampleRate,
        hpsEnabled,
        binsPerOctave: BINS_PER_OCTAVE,
        hpsHarmonics,
        hpsFalloff,
        spectralGate,
        gaussianFocus,
        aWeighting,
        peakPicking,
        magExponent,
        blackmanHarris,
        azpEnabled,
        parabolicInterpolation
      }, [samples.buffer]); // Transfer buffer for speed
    }

    // Apply temporal smoothing to display data
    for (let i = 0; i < BINS_PER_OCTAVE; i++) {
        displayChromagram[i] = displayChromagram[i] * smoothing + targetChromagram[i] * (1.0 - smoothing);
    }

    // Visual scroll bounds
    if (scrollFraction >= 1.0) {
      const pixelsToScroll = Math.floor(scrollFraction);
      scrollFraction -= pixelsToScroll;

      const ctx = canvas.getContext('2d');
      const { width: W, height: H } = canvas;

      // Shift existing canvas left
      ctx.drawImage(canvas, pixelsToScroll, 0, W - pixelsToScroll, H, 0, 0, W - pixelsToScroll, H);
      
      // Clear right edge
      ctx.fillStyle = '#000000';
      ctx.fillRect(W - pixelsToScroll, 0, pixelsToScroll, H);

      // Redraw grid lines on right edge
      ctx.strokeStyle = '#333333';
      ctx.lineWidth = 1;
      for (let semitone = 0; semitone < 12; semitone++) {
        const y = Math.round(centsToY(semitone * 100, H)) + 0.5;
        ctx.beginPath(); ctx.moveTo(W - pixelsToScroll, y); ctx.lineTo(W, y); ctx.stroke();
      }

      // Draw new frame column
      let framePeak = 0;
      for (let i = 0; i < BINS_PER_OCTAVE; i++) {
        if (displayChromagram[i] > framePeak) framePeak = displayChromagram[i];
      }

      // Smooth Auto-Gain / AGC Peak calculation
      let dtMs = safeDt * 1000;
      if (framePeak > currentPeak) {
        currentPeak = framePeak; // instant attack
      } else {
        // exponential release
        let decay = Math.pow(0.5, dtMs / agcRelease);
        currentPeak = Math.max(framePeak, currentPeak * decay, 0.001);
      }
      
      let peak = agcEnabled ? Math.max(currentPeak, 0.05) : 1.0;

      for (let i = 0; i < BINS_PER_OCTAVE; i++) {
        let val = displayChromagram[i] / peak;

        if (val < noiseFloor) continue;

        let intensity = Math.min(1.0, (val - noiseFloor) / (1.0 - noiseFloor));
        if (intensity <= 0) continue;

        intensity = Math.pow(intensity, gamma);
        intensity = Math.min(1.0, intensity * sensitivity);

        if (blackLevel > 0.0) {
          if (intensity < blackLevel) continue;
          // Rescale so values starting at blackLevel smoothly ramp up from 0
          intensity = (intensity - blackLevel) / (1.0 - blackLevel);
        }

        const y = Math.floor(centsToY(i, H));
        const hue = (i / BINS_PER_OCTAVE) * 360;
        ctx.fillStyle = `hsla(${hue}, 100%, 65%, ${intensity})`;
        ctx.fillRect(W - pixelsToScroll, y - 1, pixelsToScroll + 1, 3);
      }
    }
    rafId = requestAnimationFrame(animate);
  }
</script>

<svelte:head><title>Tune Everything</title></svelte:head>

<main>
  <header>
    <h1>Tune Everything</h1>
    <div class="header-controls">
        <!-- TEST AUDIO CONTROLS -->
        <select class="test-audio-select" bind:value={selectedTestAudio} on:change={() => {
            if (isTestAudioPlaying) { 
                audioElement.src = selectedTestAudio;
                audioElement.play().catch(e => error = e.message);
            }
        }}>
          {#each testAudioFiles as file (file)}
            <option value={file}>{file}</option>
          {/each}
        </select>
        
        <button class="test-play-btn" class:playing={isTestAudioPlaying} title="Test Mode: Play audio file" on:click={isTestAudioPlaying ? stopTestAudio : startTestAudio}>
          {#if isTestAudioPlaying}
            ⏹
          {:else}
            ▶
          {/if}
        </button>

      <!-- Intensity Meter -->
      <div class="intensity-meter" aria-label="Microphone Intensity" title="Microphone Intensity">
        <div class="intensity-fill" style="width: {micIntensity * 100}%"></div>
      </div>
    </div>
  </header>

  <div class="settings-container">
    <!-- DSP Settings Row -->
    <div class="settings-group">
      <div class="settings-label">Processing (DSP)</div>
      
      <div class="settings-row">
        <div class="control-item" title="FFT Window Size">
          <label>FFT Size ({Math.pow(2, fftSizeExponent)})
            <input type="range" min="8" max="15" step="1" bind:value={fftSizeExponent} />
          </label>
        </div>

        <div class="control-item">
          <span>Window (BH):</span>
          <label class="switch" title="Blackman-Harris vs Hann Window">
            <input type="checkbox" bind:checked={blackmanHarris} />
            <span class="slider round"></span>
          </label>
        </div>

        <div class="control-item">
          <span>HPS:</span>
          <label class="switch" title="Harmonic Product Spectrum">
            <input type="checkbox" bind:checked={hpsEnabled} />
            <span class="slider round"></span>
          </label>
        </div>
        
        <div class="control-item">
          <label>HPS Harmonics ({hpsHarmonics})
            <input type="range" min="1" max="8" step="1" bind:value={hpsHarmonics} />
          </label>
        </div>

        <div class="control-item">
          <label>HPS Falloff ({hpsFalloff.toFixed(2)})
            <input type="range" min="0" max="1.0" step="0.05" bind:value={hpsFalloff} />
          </label>
        </div>
        
        <div class="control-item">
          <label class="toggle-label" title="Applies standard A-Weighting audio curve to roll off muddy low-frequencies">
            <input type="checkbox" bind:checked={aWeighting} style="margin-right: 4px;"/>
            A-Weighting
          </label>
        </div>

        <div class="control-item">
          <label>Gate ({spectralGate.toFixed(3)})
            <input type="range" min="0" max="0.1" step="0.001" bind:value={spectralGate} />
          </label>
        </div>

<div class="control-item" title="Lower focus means more Gaussian Blur bridging pitch bins. 0.0 disables completely.">
            <label>Gaussian Blur / Focus ({gaussianFocus.toFixed(1)}x)
              <input type="range" min="0.0" max="4.0" step="0.1" bind:value={gaussianFocus} />
          </label>
        </div>
          
          <div class="control-item">
            <span>AZP:</span>
            <label class="switch" title="Automatic Zero-Padding (interpolates sub-bins)">
              <input type="checkbox" bind:checked={azpEnabled} />
              <span class="slider round"></span>
            </label>
          </div>

          <div class="control-item">
            <span>Peak Picking:</span>
            <label class="switch" title="Isolate spectral peaks">
              <input type="checkbox" bind:checked={peakPicking} />
              <span class="slider round"></span>
            </label>
          </div>

          <div class="control-item">
            <span>Parabolic Interp:</span>
            <label class="switch" title="Sub-bin peak precision">
              <input type="checkbox" bind:checked={parabolicInterpolation} />
              <span class="slider round"></span>
            </label>
          </div>
          
          <div class="control-item" title="Sharpen magnitude values">
            <label>Mag Exp ({magExponent.toFixed(2)})
              <input type="range" min="0.5" max="2.0" step="0.1" bind:value={magExponent} />
            </label>
          </div>
      <div class="settings-label">Display & Mapping</div>

      <div class="settings-row">
        <div class="control-item" title="Exponential moving average time constant (time to reach ~63% of target in milliseconds, assuming 60fps layout)">
          <label>Smoothing ({smoothingMs} ms)
            <input type="range" min="0.0" max="0.99" step="0.01" bind:value={smoothing} />
          </label>
        </div>

        <div class="control-item" title="Scrolling speed multiplier">
          <label>Scroll ({scrollMultiplier.toFixed(1)}x)
            <input type="range" min="0.2" max="4.0" step="0.1" bind:value={scrollMultiplier} />
          </label>
        </div>

        <div class="control-item">
          <label>Sensitivity ({sensitivity.toFixed(1)}x):
            <input type="range" min="0.1" max="10.0" step="0.1" bind:value={sensitivity} />
          </label>
        </div>
        
        <div class="control-item">
          <label>Noise Floor ({noiseFloor.toFixed(3)}):
            <input type="range" min="0" max="0.5" step="0.005" bind:value={noiseFloor} />
          </label>
        </div>

        <div class="control-item" title="Applies a power curve to the intensity contrast">
          <label>Gamma ({gamma.toFixed(1)})
            <input type="range" min="0.1" max="4.0" step="0.1" bind:value={gamma} />
          </label>
        </div>
          <div class="control-item" title="Cut off low-intensity visual pixels">
            <label>Black Level ({blackLevel.toFixed(2)})
              <input type="range" min="0" max="0.9" step="0.05" bind:value={blackLevel} />
            </label>
          </div>
        <div class="control-item">
          <span>AGC:</span>
          <label class="switch" title="Automatic Gain Control">
            <input type="checkbox" bind:checked={agcEnabled} />
            <span class="slider round"></span>
          </label>
        </div>
        <div class="control-item" title="Time taken for the auto-gain normalization to release back to noise floor">
          <label>AGC Release ({agcRelease}ms)
            <input type="range" min="10" max="2000" step="10" bind:value={agcRelease} disabled={!agcEnabled} />
          </label>
        </div>
      </div>
    </div>
  </div>

  <div class="main-content">
    <div class="chromagram-wrapper">
      <div class="note-labels">
        {#each NOTE_NAMES as name, i (name)}
          <div class="note-label" style="top: { centsToY(i * 100, 480) }px;">
            {name}
          </div>
        {/each}
      </div>
      <div class="canvas-container" bind:clientWidth={canvasWidth}>
        <canvas bind:this={canvas} height="480"></canvas>
      </div>
    </div>
    
    <div class="controls">
      <button class="main-btn" class:stop={listening} on:click={listening ? stopListening : startListening}>
        {listening ? 'Stop Listening' : 'Start Listening'}
      </button>
      {#if error}<div class="error">{error}</div>{/if}
    </div>
  </div>

  <div class="stats-overlay">
    <div>Audio Analysis Frequency: {analysisFps} Hz</div>
    <div>Frame Rate: {displayFps} Hz</div>
    <div>DSP Load: {displayDspTimeMs.toFixed(1)} ms</div>
  </div>
</main>

<style>
  :global(body) { background-color: #121212; color: #e0e0e0; font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif; margin: 0; padding: 0; }
  main { width: 100%; box-sizing: border-box; padding: 20px; }
  header { display: flex; justify-content: space-between; align-items: center; border-bottom: 1px solid #333; margin-bottom: 20px; padding-bottom: 10px; }
  h1 { margin: 0; font-weight: 300; letter-spacing: 0.05em; }
  
  .header-controls { display: flex; align-items: center; gap: 20px; }

  .test-audio-select {
    background: #1e1e1e;
    color: #e0e0e0;
    border: 1px solid #333;
    padding: 4px 8px;
    border-radius: 4px;
    font-family: inherit;
  }

  .test-play-btn {
    background: #333;
    color: white;
    border: none;
    border-radius: 50%;
    width: 32px;
    height: 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    font-size: 14px;
    transition: background 0.2s, transform 0.1s;
  }

  .test-play-btn:hover {
    background: #444;
    transform: scale(1.05);
  }

  .test-play-btn.playing {
    background: #4caf50;
    color: white;
  }

  .intensity-meter {
    width: 120px;
    height: 12px;
    background: #333;
    border-radius: 6px;
    overflow: hidden;
    position: relative;
    border: 1px solid #444;
  }
  .intensity-fill {
    height: 100%;
    background: linear-gradient(90deg, #4caf50, #ffeb3b, #f44336);
    transition: width 0.05s linear;
  }

  .chromagram-wrapper {
    display: flex;
    gap: 10px;
    margin-bottom: 20px;
    position: relative;
  }
  
  .note-labels {
    position: relative;
    width: 30px;
    flex-shrink: 0;
    color: #888;
    font-size: 14px;
    user-select: none;
  }
  
  .note-label {
    position: absolute;
    transform: translateY(-50%);
    right: 0;
  }

  .canvas-container { flex-grow: 1; border: 1px solid #333; border-radius: 4px; overflow: hidden; background: #000; display: flex; width: 100%; max-width: 100%; }
  canvas { display: block; width: 100%; height: 480px; }
  
  .controls { display: flex; gap: 20px; align-items: center; justify-content: center; }
  .main-btn { background-color: #2196f3; color: white; border: none; border-radius: 4px; padding: 12px 32px; font-size: 16px; cursor: pointer; transition: background-color 0.2s; font-weight: bold; }
  .main-btn:hover { background-color: #1976d2; }
  .main-btn.stop { background-color: #f44336; }
  .main-btn.stop:hover { background-color: #d32f2f; }
  
  .error { color: #f44336; }
  
  .settings-container {
    display: flex;
    flex-direction: column;
    gap: 15px;
    margin-bottom: 20px;
  }

  .settings-group {
    background: #1e1e1e;
    padding: 15px 20px;
    border-radius: 8px;
    border: 1px solid #333;
  }

  .settings-label {
    font-size: 13px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: #888;
    margin-bottom: 12px;
    font-family: monospace;
  }

  .settings-row {
    display: flex;
    flex-wrap: wrap;
    gap: 20px;
    align-items: center;
  }

  .control-item {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .control-item label {
    display: flex;
    align-items: center;
    gap: 10px;
    white-space: nowrap;
    margin: 0;
  }

  .control-item input[type="range"] {
    width: 150px;
  }

  /* Toggle Switch styling */
  .switch {
    position: relative;
    display: inline-block;
    width: 44px;
    height: 24px;
  }

  .switch input { 
    opacity: 0;
    width: 0;
    height: 0;
  }

  .slider {
    position: absolute;
    cursor: pointer;
    top: 0;
    left: 0;
    right: 0;
    bottom: 0;
    background-color: #444;
    transition: .4s;
  }

  .slider:before {
    position: absolute;
    content: "";
    height: 18px;
    width: 18px;
    left: 3px;
    bottom: 3px;
    background-color: white;
    transition: .4s;
  }

  input:checked + .slider {
    background-color: #4CAF50;
  }

  input:focus + .slider {
    box-shadow: 0 0 1px #4CAF50;
  }

  input:checked + .slider:before {
    transform: translateX(20px);
  }

  .slider.round {
    border-radius: 24px;
  }

  .slider.round:before {
    border-radius: 50%;
  }

  .stats-overlay {
    position: fixed;
    bottom: 15px;
    right: 15px;
    font-family: monospace;
    font-size: 13px;
    color: #00ff00;
    text-align: right;
    background: rgba(0, 0, 0, 0.7);
    padding: 10px;
    border-radius: 6px;
    border: 1px solid #333;
    pointer-events: none;
    z-index: 1000;
  }
  .stats-overlay div {
    margin-bottom: 4px;
  }
  .stats-overlay div:last-child {
    margin-bottom: 0;
  }

  @media (max-width: 768px) {
    .settings-row { flex-direction: column; align-items: flex-start; gap: 10px; }
    .control-item { width: 100%; justify-content: space-between; }
    .control-item input[type="range"] { width: 50%; }
  }
</style>