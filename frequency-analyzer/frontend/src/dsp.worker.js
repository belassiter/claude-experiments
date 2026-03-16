import init, { compute_chromagram } from './pkg/frequency_analyzer.js';

let initialized = false;

self.onmessage = async (e) => {
    if (e.data.type === 'INIT') {
        if (!initialized) {
            await init();
            initialized = true;
        }
        self.postMessage({ type: 'READY' });
    } else if (e.data.type === 'PROCESS' && initialized) {
        const { 
            samples, 
            sampleRate, 
            hpsEnabled, 
            binsPerOctave,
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
        } = e.data;

        const startMs = performance.now();

        // Execute the heavy zero-padded FFT and HPS entirely off the main thread
        const chromagram = compute_chromagram(
            samples,
            sampleRate,
            hpsEnabled,
            binsPerOctave,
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
        );

        const computeTimeMs = performance.now() - startMs;
        
        // WASM returns a View. Copying it into a new buffer prevents memory detatchment issues 
        // and enables us to cleanly Transfer the ArrayBuffer back to the Main Thread.
        const transferrable = new Float32Array(chromagram);
        
        self.postMessage(
            { type: 'RESULT', chromagram: transferrable, computeTimeMs }, 
            [transferrable.buffer]
        );
    }
};
