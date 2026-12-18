# ADR 0021: Breakout canvas slice 1
Status: Jason chose Breakout 18 Dec 2026; implementation slice 1.
Decision: existing WebView shell, no new renderer. stdlib game words (canvas/clear/rectangle/circle/text/frame) build a draw: command line; all game state/rules in apps/breakout/screen.tc; shell validates integer coordinates and whitelisted colour names, then generates canvas script. Page sends start/left/right taps and frame taps on a 50ms timer (20fps slice 1, not a 60fps claim). Breakout replaces calculator as bundled app; calculator source/tests retained.
Consequences: interpreter runs per frame; measure on device before speed/bytecode claims. Sound, drag input, win/lose polish later slices.
