This document summarizes the requirements for "Tune Everything"

Goal: create a Chromagram that can be used to see the tuning of multiple instruments in real time

# Overview
1. The starting point is commit in this repo https://github.com/natechols/claude-experiments/commit/38dc0d33873140f8196b561200ba126153c8ca47. This is already in our root folder. Use whatever code is useful, remove the rest.
1. We need to implement TDD. Once we decide what to keep of the existing code, backfill any tests that would be valuable going forward.
1. The app should do zero pitch finding. The goal is to show a chromagram, and the app should be pitch agnostic. This enables the app to display multiple pitches at the same time. This is really fundamental, don't mess it up!

# General UX
1. Dark mode
1. Contemporary and simply styling
1. Have the app name display at the top
1. Have a gear button display in the top right of the header. Clicking it opens a Settings modal

# Plot
1. The x-axis is time. Left is older time, right is "now".
1. The y-axis is pitch. The bottom of the plot is half-way between B and C. C is at the bottom, then C#, D, etc, through B. This should be a high resolution axis (not simply 12 increments), so the user can see if they are slightly above or below a pitch.
1. The y-axis should fold all octaves into the given space.
1. The plot area shows the intensity of all notes that are being recorded.
1. The plot scrolls from right to left, at a rate of 8 pixels per second
1. Labels for each semitone, C to B, should be to the left of the y-axis. The font size should be ~50% the height of the distance between semitones.
1. There should be a light-gray horiztonal line within the chromagram area, so the user can easily see how chromagram data corresponds to pitches. It should be underneath the chromagram data.
1. Chromagram data below the noise floor should be displayed as transparent.
1. The layers in the chromagram area should be ordered, from bottom to top: black background horizontal gray pitch reference lines; chromagram data
1. Chromagram intensity should be visualized from black (just above noise floor) to white 

# Audio processing
1. Have an option to use Harmonic Product Spectrum to remove overtones and emphasize the fundamental. Use harmonic product spectrum to filter out overtones, not to choose notes.
1. Have noise floor filtering so things below a certain dynamic range are not displayed. Make this an adjustable parameter.
1. Include any other processing that might be useful as options.

# Visualizing the data
1. The scrolling visual only needs to be updated at the frequency needed to scroll one pixel. For now, that is 8 Hz.
1. Every time scrolling one pixel is needed, draw a new intensity slice. This means for that time period, what chroma data was detected. 
1. Since the audio processing is probably processing much faster than 8 Hz, use some kind of averaged/smoothed value for the new slice.
1. Use a method where the entire dataset doesn't need to be updated every time a new datapoint is added. Maybe something like the dataset is always the same size (initialized to zeros), and slices are replaced every scroll increment, and the UI just changes what position it's rendered on. Kind of like a looping piano scroll.
1. Smooth scrolling is a high priority.

# Settings modal
1. There is a toggle button for Harmonic Product Spectrum On/Off. Default is on.
1. Have a slider to adjust Sensitivity
1. Have a slider to ajust Noise Floor
1. Have sliders, toggles, or other objects as needed for other audio processing options.

