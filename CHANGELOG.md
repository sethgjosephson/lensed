# Changelog

## 0.1.3

### Added

- An Open in Lensed button in the OpenFX plugin, on Windows: it opens the frame, its depth layers, the lens, and the look in the app, and Accept sets them on the effect.
- Handles in the viewer for Focus point and the manual source's Position in the OpenFX plugin. A drag is one undo step, and sets a key on a parameter that has keys.
- A GPU log, `gpu.log`, in the app's log folder, written by the app and the plugins. It names the graphics card, the driver, each backend that failed, and the GPU step a run ended in.

### Changed

- The OpenFX panel follows the After Effects panel: a DoF group holds the depth of field switch, the focus, the depth settings, and the depth of field settings, Flare tint is in Look, and the contamination settings are split by element.
- The light lost to smudges, hazes, and ridges follows each wavelength, so a rig with contamination renders differently.
- The Nikkor-S 50mm has the clear radii of its patent example.

### Fixed

- On Windows, DirectX 12 is tried after any failure of Vulkan. It was tried only when no graphics card had Vulkan.
- After a run that ended during a GPU step on Vulkan, the next start tries DirectX 12 first when `dxcompiler.dll` is found.
- An error while the engine closes after a failed render no longer ends the app or the host.
- The error for a graphics card that cannot start the engine names each backend tried and its error. Software adapters are refused by name, and depth of field names a card that allows too few storage buffers.
- A smudge on a rear element carries the energy of its coverage.
- Accept in the After Effects plugin leaves the layer gains the app did not change as they were.

## 0.1.2

### Added

- A Sources dropdown in the app's Quick tab. In a window opened from Nuke it and the From Nuke block change the Sources choice (Plate, 3D, Manual, Plate + 3D), and Accept sets it on the node. The link carries the Scene input's lights on every choice when the scene has a camera.

### Changed

- Every lens of the library has the iris mechanism on: the opening is round wide open and the blades turn as the lens stops down. A rig file without `iris.mechanism.enabled` keeps it off. A Nuke node, an OpenFX effect, or an After Effects effect saved with an earlier version keeps it off, until another lens is chosen, Reset to lens is pressed, or Mechanism is switched on.
- Focus point in the After Effects plugin picks Focus depth (mm) from the depth under it, with a keyframe when Focus depth (mm) has keyframes; Focus from has Rig, Distance, and Depth.
- The After Effects panel follows the Nuke node: a DoF group after Lensed holds the depth of field switch, the focus, the depth layer, and the depth of field settings, the contamination settings are split by element, and controls that do not apply are grayed out.
- f-number and Zoom in the After Effects plugin animate, and every frame renders the value the control shows; the plugin leaves their keyframes as the user set them.

### Fixed

- An f-number below the lens's wide open one is named with the f-number rendered: in the plugins' warnings, the After Effects Warnings rows, the Nuke node's line under Zoom, and the app's quick panel. The Nuke node's focal plane setup view takes the f-number rendered.
- The From the host block of the app says which choices are set on the node or the effect, and shows the Plate choice.
- The app's desqueeze follows the plate's pixel aspect, from the host's input format or the file's header, so a plate of pixel aspect 2 on a spherical lens shows as the host's viewer shows it.
- A portrait plate turns the sensor of a spherical lens, as a camera held on its side: a 36 by 24 mm lens sensor is 24 mm wide and 36 mm high on a 2:3 portrait plate, in the app and every plugin. A sensor width typed by hand, fitted to a camera, or set by Fit to plate stays the horizontal side (`sensor.turn`).
- The sensor response's low pass filter and mosaic act on the light Lensed adds, not on the plate, which a camera has filtered and mosaiced already: a plate keeps its sharpness with Sensor response on. A plate drawn through the depth of field or the lens blur passes through too.
- The After Effects plugin shows the Barrel and hood settings, which were missing from its panel.
- The After Effects plugin keeps an effect's engine and the warnings of its last render while any copy of its sequence data lives. The setdown of one copy, such as the render thread's, released them, which made a new engine and could leave the Warnings rows at None after a change.
- A Nuke script saved with another lens library keeps its lens, its rig file from the app, and its rig overrides when it loads and on Refresh lens library. The Lens dropdown's new entries chose the lens at the saved index for a moment, which dropped a rig file from the app and a rim finish set by hand.
- The app opened from After Effects or Nuke draws the manual source as the plugin renders it: flares and a starburst with no disk of its own, at the plugin's energy. It drew a large round glow that hid the starburst. The source keeps its pixel and size through a lens change in the app.

## 0.1.1

### Fixed

- The Open button of the desktop app opens files by their path, so macOS no longer converts an EXR to a PNG.
- A failed native frame is drawn again before the viewport switches to the browser engine, and an error of the depth of field keeps the native viewport on.
- After Effects 2025 no longer stops responding when it renders two frames of the effect at once.
- Open in Lensed in the After Effects plugin sends the frame at the current time with its depth layer. It sent no depth, and could send another frame or none.
- A focus, scene unit, or plate squeeze changed in the app comes back to the After Effects controls.
- A frame After Effects stops early no longer shows a No depth layer warning.
- A change made while depth of field sets up a frame stops that frame, and a blur too wide to draw is reported at once. A wrong depth unit could hold the viewport for minutes.
- A plate opened while the app starts keeps its frame size, and sources read from a plate that was closed meanwhile are left out.
- About shows the version.
- Track sources in the OpenFX plugin reads only the frames a source can be carried over, so a still or an adjustment clip in DaVinci Resolve no longer hangs.
- On macOS the Python sidecar ends when the app is force quit or crashes.
- The plugins, the app, and `lensed render` open Vulkan alone on Windows, and DirectX 12 only where no adapter has Vulkan. After Effects could crash when DirectX 12 was opened beside it.
- The plugins, the app, and `lensed render` no longer open an OpenGL context unless `LENSED_BACKEND` names `gl`.
- A Raw depth checkbox in the After Effects plugin reads the depth layer's values without undoing the curve of Colorspace.
- The Nuke release file holds every module of the panel.
- The OpenFX plugin places the manual source and Focus point in hosts that return float defaults, such as DaVinci Resolve.
- The sensor response of a plugin render follows the view exposure.
- The app's PNG preview shows the sensor response of the light at `render.exposure`.
- Depth channels written by Blender and other renderers are recognized.
- The native viewport stays on when a depth layer fails to read.
- The packaged app writes its project folder (uploaded plates, imported video) and relative outputs to a folder of the user instead of its install folder (`docs/APP.md`, User folders).
- Release builds carry no absolute path of the build machine.
- The Windows installer replaces the Python folder of an earlier install as a whole.
- The macOS OpenFX bundle carries an Info.plist and a signature over its resources.
- The Linux OpenFX plugin links no OpenGL library, carries its own C++ runtime, exports only the OpenFX entry points and the Lensed functions, and is stripped in the release files.

### Added

- A dropdown of the file's channels for the depth channel (Sources, Depth layers).
- A coating measured as a reflectance table against wavelength.
- Help > Report a problem and Help > Copy diagnostics in the desktop app.
- A log file in release builds of the desktop app, and a notice after a run that ended unexpectedly.

## 0.1.0

- Browser app on WebGPU with a Python sidecar for EXR, USD, video, and OpenColorIO.
- Desktop app in a Tauri 2 window with the native engine (Windows).
- Rust engine on wgpu, with a C ABI (`lensed.h`) and a command line renderer.
- OpenFX plugin, Nuke panel, and After Effects plugin.
- Layers: primary, ghosts, starburst, glare, bloom, halation, contamination, edge scatter, barrel reflections, sensor dust, sensor response, noise, grain, lens blur, and depth of field.
- STMaps of the lens distortion, monochrome and chromatic.
- Sources from the plate, from USD stages, and placed by hand, with tracking and flicker.
- Lens library: 29 patent and reference prescriptions, 55 flare lookalikes, and 187 patent examples.
