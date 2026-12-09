# Changelog

Changes of VIda LARP on top of its base: [LarpCity](https://github.com/larpcity/larp) since 1.6 (before: `iceboerg00/larp-amd`,
on top of [gamingwithhomie/larp](https://github.com/gamingwithhomie/larp)).
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [VIda LARP 1.6] - 2026-12-09 (test)

VIda LARP's changes moved onto **LarpCity v1.3.1-amd-rc.2** (`larpcity/larp` `064df784`, the commit of its
release zip), in place of larp-amd. 1.2 to 1.5 were local test builds and were not published; what they
found is in here. A test build: built, its unit tests pass (1,045) and its pipelines warm with no error,
not yet played in the world.

### From LarpCity (v1.2.4-amd to v1.3.1-amd-rc.2)
- Everything of LarpCity's AMD line, among it: native ultrawide output (3440x1440, 5120x1440), F10 rows for
  the vignette, film grain, lens flares and field of view (experimental), an experimental weather fix (off),
  `user.ps1` / `user.env` for your own launch settings, faster first load, the alias pool's residency fix.
- Its own `LARP_QUAD_PREWARM=1` replaces VIda's pre-warm of quad mask variants by target set.

### Added
- **`LARP_MENU_CLOCK_MS`** (and `LARP_MENU_DRAWS`, default 1000): menus at their own interval. The game moves
  a fixed 1/30 s of game time per frame, so the world must run on a 30 Hz clock, but the pause map and the
  menus at 30 are poor. A menu is told by its draw count (the map about 150 a frame, the title screen 11,
  the world 3,000 to 11,500): 15 frames in a row under the limit take the menu interval, the first frame over
  it goes back to the world's.
- **`LARP_RPF_PATCH`**: a manifest of replacement files for reads of the game's archives (archive, offset,
  size, file), served in place of the archive's data without touching the files on disk; relative paths
  from the manifest's folder. Car packs (`Zelbrad/VIda-R34`) use it.

### Kept from 1.0 / 1.1
- No vignette, screen gradient or overlay (`postfx_strip.rs` and the replaced composite `7c649c422f6208e4`),
  the aim and speed vignettes skipped; the legacy UI canvas at the screen's shape at 3440x1440 (5160x2160,
  `LARP_UI_CANVAS=4k` for 3840x2160); `LARP_SET_<KEY>`; `LARP_CLOCK_MS`; `LARP_WARM_ALL=1`; the title's own
  settings values and the hitch and memory lines in the log (`LARP_HITCH_MS`, `LARP_MEMORY_LOG_S`).

### Changed
- The package's launchers should run the clock at the game's own **33.333 ms** (`LARP_CLOCK_MS`): on the
  16.667 ms clock of 1.0 / 1.1 every frame above 30 a second ran the world faster than real time (cars and
  people too fast), which a faster base made common. Frame generation still shows 60.
- `LARP_NO_LIVE_QUADS=0` is no longer needed: the move to LarpCity rebuilds the shader cache once anyway.

### Removed
- The 64-way split of the descriptor mirror's lock from 1.0 (LarpCity has its own opt-in,
  `LARP_DESCRIPTOR_STRIPES`).

## [VIda LARP 1.1] - 2026-12-06

VIda LARP 1.0's changes moved onto larp-amd v1.1.8 (`iceboerg00/larp-amd` `0e95de6`).

### From larp-amd v1.1.8
- **Cutscene audio**: the XMA decoder's state and its ring have locks of their own, so the title's
  mixer no longer waits on a decoder and sound no longer drops out in cinematics.
- Ray tracing's UAV barriers only where needed, the 5 s sweep without a wait for the card, leak fixes,
  a cap on views without an owner, PSO blobs scoped to their device; `LARP_EVEN_PACING` upstream.

### Added
- **`LARP_WARM_ALL=1`** (the package's launchers): every listed pipeline is created at the menu,
  from its blob if it has one, none passed over, so the AMD driver compiles and keeps each one there
  and not on the first drive that asks for it. Quad mask variants are made for every listed pipeline
  that draws to a target set a variant was drawn with (not only for keys a draw asked for before).
  The first menu after an update waits longer once; the process holds some 3 to 4 GB more memory.

### Changed
- The package's launchers set `LARP_NO_LIVE_QUADS=0`: shaders translated as in 1.0, so the shader
  cache stays valid and the picture is the same (larp-amd 1.1.8 changes some 3,400 pixel shaders on
  AMD by default, a crash fix for other cards).

### Removed
- The 2560x1080 output size of 1.0 (3440x1440 kept), the even pacing of generated frames
  (`LARP_FG_PACING=even`) and 1.0's test switches (`LARP_TABLE_STATS`, `LARP_FG_FLAGS_ADD`/`_REMOVE`,
  `LARP_FG_FIXED_CAMERA`): they did not carry over to larp-amd 1.1.8's frame generation.

## [VIda LARP 1.0] - 2026-12-06

`Zelbrad/VIda-LARP`: this fork with the look and pacing of the VIda build, for AMD Radeon RX 9000.
Two tiers from the package's launchers: Default (the console's settings) and Max (ray tracing above
the console), each with FSR frame generation on or off.

### Added
- **No vignette, no screen gradient, no overlay** (`LARP_VIGNETTE`, `LARP_SCREEN_GRADIENT`,
  `LARP_SCREEN_OVERLAY` = 0): the composite's and the luminance grid's programs edited before
  translation (`postfx_strip.rs`), the replaced composite `7c649c422f6208e4` edited alike (both
  together, or squares show in the sky), the aim and speed vignettes skipped.
- **True ultrawide**: 3440x1440 and 2560x1080 output sizes in F10, the title's display mode table,
  aspect and output size patched, the swap chain made at the output size; the title's legacy UI canvas
  kept at the screen's shape (round prompts stay round).
- **Pacing**: `LARP_CLOCK_MS` (our clock apart from the title's rate), `LARP_EVEN_PACING`,
  `LARP_FG_PACING=even` (generated pictures at even steps).
- **`LARP_SET_<KEY>`**: any of the title's own settings fields for a run, without writing the file
  (Max: `REFLECTION_QUALITY`, `MIRROR_QUALITY`, `BVH_QUALITY`, `RT_DIRECTIONAL_SHADOWS` ultra,
  `GLOBAL_ILLUMINATION_QUALITY` high); the log names the title's own values.
- Test switches, off unless set: `LARP_TABLE_STATS=1` (descriptor table counters every 5 s),
  `LARP_FG_FLAGS_ADD`/`LARP_FG_FLAGS_REMOVE` (FSR frame generation creation flags),
  `LARP_FG_FIXED_CAMERA=1`; `LARP_TRACY_FINE` profiler zones inside a draw's bind.

### Changed
- The descriptor mirror's lock (`HostHeap::made`) split in 64 stripes by slot: the title's eight
  recording threads waited on one lock for ~5 ms of each frame (summed); about 2 fps more on the
  Default tier in the runs of 2026-12-06.

## [2026.12.05-amd-3] – 2026-12-05

Same `larp.exe` as 2026.12.05-amd-2; the package changes.

### Added
- **`gpu_debug = on`** in `options.ini` (`LARP_D3D12_DRED=1`): for each list of commands the runtime
  keeps how far the card came and the shader programs it ran, so a crash ("device removed",
  "device hung") names them in `logs\play.log` instead of "no breadcrumbs". Costs some speed;
  turn it on only to send a log of a crash. Off by default.

## [2026.12.05-amd-2] – 2026-12-05

Based on gamingwithhomie/larp up to **v1.0.10**.

### Added
- **Darner mouse and keyboard** as an option (`darner_mouse = on` in `options.ini`, or `LARP_MNK=1`):
  the mouse turns the camera 1:1 instead of emulating the right stick; mouse buttons follow the seat
  (on foot, driving, flying). Click into the window to capture the mouse, **F6** lets it go and takes it
  back, **[** and **]** change the sensitivity. Off by default; when on, the built-in mouse and keyboard
  is not used. Port by IndianStalker of Darner's code (GPL-3.0).
- **`bindings.ini`** beside `series-x.cmd` is read for the Darner keys without a switch
  (`LARP_MNK_BINDINGS` still wins). The package ships one with Darner's defaults.
- **Borderless fullscreen** in the F10 menu (on/off, takes effect at once, `LARP_BORDERLESS`).
  Alt+Enter still switches.
- **FSR frame generation version** can be pinned: `fsr_fg_version = 3.1 | 4.0` in `options.ini`
  (`LARP_FSR_FG_VERSION`). A pin the runtime refuses falls back to its own pick.
- **`LARP_FSR_VERSION=3`** pins the FSR upscaler to 3.1.6 (from gamingwithhomie's `amd-test`).
- `options.ini`: `wave_lanes`, `darner_mouse`, `fsr_fg_version`.
- The pipeline progress panel says that you can continue once the pipelines are compiled.

### Changed
- **English is the default language.** The OS language only when asked for (`LARP_LANGUAGE=auto`);
  any language can still be picked in F10.
- Merged gamingwithhomie/larp v1.0.7 to v1.0.10: water surface mosaic fix, letterbox/pillarbox on
  16:10, 21:9 and 32:9 monitors, faster pipeline prewarm, indexed DirectStorage checks, phone call
  audio, custom resolution fix, 7 UI languages, smoother built-in mouse look, stable shader cache keys
  across line endings.

### Fixed (AMD Radeon)
- **Faces and water:** compute programs that a card with 64-lane waves refused to translate (they were
  dropped, 14 dispatches per frame) are now tried without their early-outs and skips, and, if still
  refused, translated with the forms for 32-lane waves that are tested on NVIDIA. Every program that
  translated before stays as it was.
- Four replacement shaders made for 32-lane waves declare `WaveSize(32)`, so an AMD card runs them as
  NVIDIA does.
- **BVH builder atomic UAV fences** on AMD (`LARP_BVH_FENCES=0|1` overrides; from gamingwithhomie's
  `amd-test`, a port of VIctory-Belobug-AMD / Darner).

### Notes
- Use the **complete ZIP**: `bin\larp.exe` belongs to the `bin\shader-replace` of the same package.
- The first start translates every shader once (20 to 30 minutes).
- Known: with frame generation on as a Series X, the HUD wobbles (it goes through the interpolation);
  as a Series S it does not.
- Tested on an AMD Radeon RX 7800 XT (RDNA 3) with ray tracing on.

## [2026.12.05-amd-fix] – 2026-12-05

Based on gamingwithhomie/larp `1c2a608` with its changes up to `d5656ef3`.

### Fixed (AMD Radeon)
- **Black picture:** the descriptor heap is 1,000,000 views on every card, as on NVIDIA. On AMD it was
  2,097,152, while the replacement shaders have the slots of a 1,000,000-view heap built in (the null
  slots 606,782 and 999,999 and the heap view at 606,783): lighting and ray-traced shadows read other
  views and the picture came out black. `LARP_VIEW_HEAP=uncapped` keeps the larger heap.

### Added
- `LARP_HOST_MAX_WAVE` (32 or 64): the wave width the shader translator assumes; the card's widest by
  default.

### Notes
- The first start translates every shader once.
- Tested on an AMD Radeon RX 7800 XT (RDNA 3) with ray tracing on.
