# Concat comparison and selective integration — 1 December 2026

Compared Clovercut `fd6f1743` (0.2.7) with Concat `437d635d`, fetched on 1 December. The previous delta ended at `a7cda105`. Work is on `integration/upstream-2026-12-01`; this does not change the release version or publish a release.

## Inventory and scope

Ancestry before integration: **506 ahead / 688 behind**. Those numbers count commits, including merges, already adapted changes and upstream repository policy; they do not count missing features.

The new delta contains **265 non-merge commits**. The [complete inventory](data/2026-12-01-upstream-review.json) records titles and decisions: 31 commits adapted wholly or selectively, five existing/different-architecture cases, 40 repository/toolchain changes not selected, and 189 follow-up entries (30 document migration, 31 mobile, 12 runtime architecture, 24 test/corpus adaptations, 92 other follow-ups). Deferred entries are subsystem/title triage, not a claim that every patch was fully reviewed or that all remaining differences are safe to ignore. Older backlog decisions remain in the previous audits.

## Implemented

| Area | Upstream commits | Clovercut behavior |
| --- | --- | --- |
| Playback | `d7e2bcbd`, `5892d013`, `a9f47d9f`, `d3b3b3c6` | Recover poisoned decoder locks; keep prior cached sound while a changed treatment decodes; advance on wall time without an audio device; release mouse selection focus so Space works. Retain continuous retime, audio-bus exclusion rules and diagnostics. |
| Media | `aa97dce6`, `89b2ffcd`, `65cdbc18`, `0d4db308` | Cover art does not become video; remuxed audio uses the new container's tag; waveform failures name the cause; import picker accepts MTS/M2TS. |
| Freeze frames | `91f0dc4e` | Shared host helper writes full displayed resolution as lossless PNG, retaining alpha and explicit colour range. Window maps the playhead through the existing speed curve. Existing stronger cache ownership rules retain freezes and other derived source media. No new API freeze method is introduced. |
| Persistence | `bcfbeca3`, `0101c42c` | JSON floats reopen bit for bit; recents use the existing flushed atomic writer and a process-wide read/modify/write lock. Existing project model, path handling and unlimited recents retained. |
| Waveforms | `312b9109` | Lane waveforms use no amplitude floor before volume scaling; unscaled library previews retain the silence hairline. Adapted to Clovercut's monolithic studio and f64 timeline model. |
| Logging | `b3a831ae` | Bounded asynchronous stderr queue prevents an unread pipe from stopping ordinary log callers; console is drained with a deadline at shutdown. Existing file logging and execution architecture retained. |
| Graphics | `da9785e2`, `e5dc38f9`, prerequisite `095f3853` | Readback waits for its own callback on a shared device; Windows uses DX12, WARP, then existing CPU recovery rather than OpenGL. Instance configuration is shared with the upscaler; local memory budgeting and validation retained. |
| Windows window | `9e02c83d` | Frameless edges and corners initiate native resizing. |
| Expression safety | `788d1322`, `46aba23f` | Reject excessive nesting/token counts; overflow continues as a float instead of panic/wrap; retain regression seeds and property tests. |

## Creative catalogue

**16 new effects**: CRT, Scan Lines, Displace, Glitch, VHS Tracking, Lens Flare, Split Screen, Mirror, Blur Frame, Zoom Pulse, Duotone, Flash, Strobe, Flicker, Beat Pulse and RGB Flash.

**Six transitions**: Flash Transition, Luma Wipe, Doors, Blinds, Mosaic and Ripple. The Flash shelf is available in the existing library category bar.

Sources: `22f99792`, `94c3e8ae`, `c6874c10`, `a788e9f7`, `6c082f14`, `eb9527bc`, `4d3b0a14`, `5f65b4a2`. Upstream's replacement Old Film, Kaleidoscope and Light Leak schemas are deliberately not imported: saved Clovercut projects use different parameter keys/defaults. Existing implementations and cards are retained.

New cards are generated with the application's actual host painter at **480×270**, rather than accepting upstream's square assets or weakening the card contract. The reusable `concat-host` example `render_cards` renders selected package IDs.

## Deferred integrations

- `concat-doc` ticks/typed-ID/snapshot migration and its import/API changes require coordinated document conversion and saved-project round-trip tests. Current unknown-field preservation, typed tracks, captions, masks, undo and stable IDs remain.
- Scheduler, isolated export/transcription processes and resumable export need coordinated lifecycle, cancellation and crash recovery qualification.
- Bungee/concat-stretch does not replace the existing continuous Rubber Band audio path in this batch. Existing speed-curve playback and export regressions must remain green.
- Native mobile rewrite, new inference/speech engines and model assets, beat detection, fullscreen preview and further timeline/settings controls remain follow-ups.
- Upstream Rust 1.95/Slint 1.19.1 and GPU heap allocator changes are not transplanted into the pinned Clovercut renderer/toolchain.
- Native AAC failover targets an encoder path Clovercut is not currently using; the FFmpeg AAC path stays intact.

## Validation

Native checks on Linux, Rust 1.93.1, with the established `.env.local` FFmpeg/ORT/Sherpa environment (never committed):

- `cargo test --offline --locked -p concat-effects -p concat-project -p concat-media -p concat-render -p concat-host -p concat-log -j1 -- --test-threads=1`, with `CONCAT_REQUIRE_GPU=1`: **1,017 passed, zero failed, 16 ignored**, across 33 unit/integration/doc-test suites. Ignored tests retain their existing manual/network/platform requirements.
- Includes continuous tempo/source-clock, unity return and exported MP3 regressions; treatment replacement; no-device wall clock; full-resolution PNG/alpha; concurrent recents; exact float round-trip; all package shader defaults/probes/transitions; and six shared-device compositors drawing 300 frames each without loss.
- `cargo clippy --offline --locked` for those six crates plus `concat-cli`, all targets, `-D warnings`: passed.
- Native host `render_cards` built and generated all 22 new cards on the real compositor. `check_bundled_cards.py`: **163 visual packages**, all 480×270. CRT preview visually inspected.
- Locale and model inventory checks passed. `cargo fmt --all --check` and `git diff --check` passed.
- `python scripts/check_home_ui.py --offline --suite media` and `--suite effects`: both strict Clippy and execution passed. Exercises real Slint controls: selection/focus/chords, text/timeline isolation, thumbnail hover debounce/retarget/cancel, disabled cards and source-only shelf routing.
- The first full desktop CI for `60c1ff2c` [failed before compilation](https://github.com/tulcoturo/clovercut/actions/runs/46672111973): the Ubuntu archive downloads stalled and the System libraries step exceeded its 15-minute timeout. The earlier [headless workflow](https://github.com/tulcoturo/clovercut/actions/runs/46671419912) was cancelled. Neither qualifies the generated app or Windows. Local results above stand separately; the second round is submitted for a fresh remote run.
- Native Windows behavior and the complete generated application are not qualified merely by these Linux engine/isolated UI checks. No release is published by this integration.

## Second round after follow-up

Four further independent fixes were justified after examining the deferred patches in detail:

- `96984be8`: paced export holds the last decoded picture through AAC duration overhang. A feed beginning after video end uses the existing seeking pool. Keep Clovercut's deep-frame/cutout decisions and use its explicit canvas API in the regression. Twelve contiguous clips at both 24 and 30 fps are checked frame by frame in export and preview.
- `7e16f13b`: average-bitrate AV1 omits the unsupported SVT maximum-rate limit instead of silently falling back to libaom. Test confirms the encoder actually opened; its file handle closes before Windows cleanup.
- `8a820c59`: hold inspector section option models across repeated playback publication. Preserve Clovercut's caption, batch-volume and Audio Speed branches; explicitly invalidate on language changes.
- `1eb8675d`: derive menu highlighting from the popup's real open state, so Escape/outside dismissal clears it.

The existing isolated publication suite now also imports and exercises the real inspector and context menu. It presses Enhance, republishes selection for 60 playback ticks, releases the pointer and checks that Enhance opens; then verifies menu open state clears on Escape.

Native regression command for `concat-export`, `concat-media` and `concat-host`: **522 passed, zero failed, 15 ignored** (17 unit/integration/doc-test suites). SVT-AV1 was available and actually used. This is a separate rerun of affected suites, not 522 additional unique tests over the first round.

Second-round strict Clippy for all targets of `concat-export`, `concat-media` and `concat-host` passed. The expanded isolated publication suite passed strict Clippy and execution, including the inspector press/publication/release and menu Escape checks. Format and whitespace checks passed. Production/test source snapshot: `d5192822`; subsequent report commits do not change that source.
