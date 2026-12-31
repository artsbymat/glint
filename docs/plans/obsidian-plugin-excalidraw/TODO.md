# Excalidraw release checks

Use the [fixture guide](../../../fixtures/excalidraw/README.md) and the
[pinned reference exports](UPSTREAM.md#paired-visual-exports). Compare all
six scenes in light and dark modes. Record browser versions and distinguish
touch emulation from tests on physical devices.

- [ ] Firefox. Investigate the geometry and pixel differences in Images. Verify clipboard and touch interactions.
- [ ] WebKit. Investigate the pixel differences in Text and Images. Recheck WebM playback, embedded audio and the full interaction suite.
- [ ] Native browsers. Test Safari on macOS, Safari on an iPhone or iPad, and Chrome on Android. Verify page scrolling before activation, pinch zoom, double tap and fullscreen where supported.
- [ ] Release review. Record results and unresolved differences against the [viewer specification](SPEC.md). Check redistribution notices and review staged files and commit messages for credentials, personal information and machine-specific paths.
