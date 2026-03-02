1. "I want to create a simple web applet that connects to the microphone and
displays the dominant frequency in the input signal, in Herz. The applet
should use the Svelte framework for the GUI components. The code to analyze
the signal and determine the frequency should be written in Rust and compiled
to WebAssembly."
2. "I need to install Rust first!"
3. "The project is now built"
4. "Instead of displaying a single frequency, I want a 2D plot showing the
amplitude of all major frequencies detected in the signal, on a base-2
logarithmic scale from 1 Hz to 2048 Hz."
5. "The signal being input is a musical instrument whose sound is a series of
overtones. The lowest major frequency is the actual note heard by the
listener, and the rest are secondary overtones. Add a display of the current
pitch in Hz as determined by the root overtone. The X-axis should start at
16Hz. Increase the scale of the Y-axis by 4x."
6. "The Y-axis limits are too large to see the peaks clearly. Please add a
vertical line indicating the root frequency on the plot. Please display the
note name above each overtone."
7. "Given a reference pitch of A4 = 440Hz, shade the overtones based on
deviation from perfect intonation, going from green (perfect) to red (maximum
deviation). Increase the font size for the labeling of frequency peaks."
8. "I want to add a display of the overtone series in musical notation, as
whole notes on a grand staff located to the right of the plot. Use the VexFlow
 library to display the notes" (interrupted)
9. "Use the abcjs library instead of VexFlow" (interrupted)
10. "I want to add a display of the overtone series in musical notation, as
whole notes on a grand staff located to the right of the plot. Use the abcjs
library to render the staff."
11. "The abcjs foreground is too light and hard to read"
12. "The abcjs frontend is now being displayed as dark grey on black. Please
change back to black on white. Fix the height of the abcjs widget to be the
same as the plot, with the musical staff center-aligned." (interrupted)
13. "The abcjs control should be fixed to a range of A1 to A8, and should have
 the CSS updated to set the color attribute to black." (interrupted)
14. "Update the abcjs control to always have the height appropriate for
displaying the note range A1 through A8"
15. "The height of the SVG is still auto-sizing based on the notes displayed."
 (interrupted)
16. "The abcjs control should be fixed to a range of A1 to A8, and should have
 the CSS updated to set the color attribute to black." (interrupted)
17. "Update the abcjs control to always have the height appropriate for
displaying the note range A1 through A8"
18. "Please remove the anchor notes and ledger lines, these distract from the
rest of the chord in the abcjs plot"
19. "Please make the range of the frequency plot configurable with additional
controls, defaulting to 32Hz to 2048Hz."
