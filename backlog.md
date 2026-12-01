# My Luma enhancement backlog

The short list of enhancements Stephen wants, sorted by priority (cut to these on 2026-12-01). Everything else, finished, rejected or archived, is in [backlog-archive.md](backlog-archive.md); nothing there is deleted and any item can come back. New finds wait under "New from the scout" until Stephen keeps or archives them.

Priority: **1** highly recommended · **2** nice to have · **3** maybe · **4** no.

Status: Open, Done (kept on the list), or whatever Stephen sets. A priority or status Stephen sets is never changed by the scout.

Type: **Stability** (keeps Luma from breaking or getting stuck) · **Performance** (speed, smoothness, power) · **Platform** (build, install, updates, backups, diagnostics, things that run behind the scenes) · **Feature** (something you see or use on the TV).

Risk: how likely it is to break something that works today, conflict with My Luma's own changes, or change how things feel. **Low** small and self-contained · **Medium** touches shared code or changes behaviour, needs a test on the TV · **High** large, conflicts likely, or goes against a rule (system controls, losing features).

## Guiding principles (go-forward, set by Stephen 2026-11-20)

Every item is weighed against these, in this order:

1. **Stability is critical.** Nothing may introduce stability issues; weigh every item against that first.
2. **Performance.** No noticeable slowdowns. Items that improve performance are strongly considered.
3. **Simplicity.** Avoid adding too many complex features.
4. **Never lose what works today.** New things are opt-in and off by default; existing behaviour only changes if Stephen chooses.
5. **Offline first, nothing new to keep secret.** Prefer items with no network need. Anything online fails quietly, caches, and keeps keys out of logs and backups.
6. **Easy to back out.** Every change can be undone with a setting or by rolling back a release.
7. **Keep upstream merges cheap.** Prefer small, self-contained cherry-picks over rewrites of shared code.
8. **Gentle on the OLED.** No new bright static elements; ambient stays dim at night with pixel shift; idle animations rest.
9. **No LG system controls.** (Standing rule.)

Scoring guide: Priority 1 is for Low or Medium risk stability/performance items and small features that add no complexity. High-risk features are 3 at most, and 4 if they also add complexity or cost performance. Network-dependent features are 3 at most unless Stephen raises them.

## Decisions log

- 2026-11-20: Stability/platform order agreed: B01 + B02 first, then B05, B04, B07. B64 and B24 rejected; B38 parked.
- 2026-11-21: "Return to the launcher when an app closes" checked on the TV: Stephen never sees LG Home, so Home takeover already covers it. No row.
- 2026-11-21: Holidays setting (Take over / Mix in / Off) shipped in 4.11.0; gradient strength levels in 4.10.0.

- 2026-11-22: **True fork.** My Luma keeps its own Home takeover and will not follow upstream v4 / Home Chooser. Upstream is a source of small, self-contained cherry-picks (like B01, B02, B72), not full merges.
- 2026-11-22: At power on fixed to follow tvpower's power state (the G5 stays in Active Standby when turned off, it doesn't suspend).

- 2026-11-23: B80: version jumped to 10.0.0 and the app id change is being planned (ideas/app-id-change.md); start only with Stephen's go-ahead.

- 2026-11-23: Backlog duplicates note checked: B56, B58, B59, B64 and B78 each appear once; nothing to remove.

- 2026-11-23: My Luma renamed **Lume** (id com.theshadillac.lume, 1.0.0, Glow icon). The 11.0.0 com.theshadillac.myluma release is superseded and was never installed.

- 2026-11-24: Plex tile logo now in colour (gold chevron), Lume 1.0.1. Other single-colour tile logos stay as they are; no icon pipeline rework for now.
- 2026-11-25: Lume 1.0.2 (B88, B96, B107, B108) and 1.1.0 (clock styles: Glass, Thin, Bold, Stacked, and analog Minimal, Ticks, Dots, Ring; Home and ambient) released. B109 and B97 approved, each pending a TV check first. B92, B89, B99-B102, B111-B116 skipped.
- 2026-11-25: Lume 1.1.1 (B109) and 1.2.0 (Discover marks photos already saved, by Unsplash id from 1.2.0 on; New collection on the TV, kept while empty, removable while empty) released. B97 dropped (no brand logos stored on the G5). Ambient at power-on: Home showed briefly before ambient faded in.
- 2026-11-25: Lume 1.2.1 sets up a fully faded-in ambient screen when tvpower announces "Request Power Off" (Lume in front), so the TV wakes straight into it; dropped if the TV wakes into another app.
- 2026-11-27: Lume 1.2.2 also sets up the ambient screen when the TV is turned off from inside an app (1.2.1 only did it with Lume in front); a wake back into the app drops it after 15 s.
- 2026-11-27: Lume 1.2.3 (B129 ambient ignores remote jitter, B118 300 MB storage guard, shader timing log) and 1.2.4 (B122) released. B127 waits on the shader timing from the TV. B131, B117, B132 rejected; B123-B126, B128 skipped.
- 2026-12-01: **Backlog cut.** All 125 open items rescored: 13 kept, 7 already covered (Spotlight, music, Seerr), 2 belong elsewhere (B144 Receiver Volume, B116 TV security), 103 archived with reasons. Lume's own plans added as B166–B170 (Planned). New scout finds now wait under "New from the scout"; only priority 1–2 finds are proposed, the rest go straight to the archive. Main list kept to about 20.

## New from the scout

New finds rated 1 or 2, waiting for Stephen to keep (moves into a table below) or archive.

| # | Priority | Type | Risk | Name | Description | Example | Added | Status |
|---|---|---|---|---|---|---|---|---|

## 1. Features

Things you see or use on the TV.

| # | Priority | Type | Risk | Name | Description | Example | Added | Status |
|---|---|---|---|---|---|---|---|---|
| B16 | 1 | Feature | Low | Night amber ambient palette | At night, ambient clock switches to very dim amber-red; brighter morning view in set hours. Colours only, no picture changes. | [link](https://github.com/WMSDev1/TeleDash-Pro) | 2026-11-19 | Open |
| B19 | 2 | Feature | Low | Upstream: Down does nothing when drawer is empty | Stops Down opening an empty drawer when every app is a favourite or hidden (#339). | [link](https://github.com/ecklf/lg-luma/pull/339) | 2026-11-19 | Open |
| B90 | 2 | Feature | Low | Steady-width clock digits | Clock digits all take the same width (tabular figures) so the time and anything after it stop shifting sideways each minute. Also: [webos-tv-enhancer](https://github.com/joaowatanabe/webos-tv-enhancer#features). | [link](https://github.com/ViieeS/mytvlauncher/commit/a75a65b) | 2026-11-24 | Open |
| B162 | 2 | Feature | Medium | App list refreshes when apps are installed or removed | Listens for webOS app-list changes and re-reads the list once after 1.5 s of quiet, holding off while a menu is open, so a new app appears without "Refresh apps". Check first whether Lume already re-reads on each show. | [link](https://github.com/ViieeS/mytvlauncher/commit/b3c416c) | 2026-11-30 | Open |
| B164 | 2 | Feature | Medium | Auto shade under the clock on bright wallpapers | An optional "Auto" gradient level measures how bright the wallpaper is behind the clock once per picture and darkens only as much as needed to keep the text readable. | [link](https://github.com/manishslal/TV-CleanSlate/commit/98856a0) | 2026-12-01 | Open |
| B166 | 2 | Feature | Medium | Spotify Connect for the music | Lume shows up as a speaker in the Spotify app (unofficial librespot; needs Premium). Experimental. | [link](https://github.com/librespot-org/librespot) | 2026-12-01 | Planned |
| B167 | 2 | Feature | Low | More music sources | Genre or decade mixes and artist radio from the Plex library (Plex Pass), beside library, playlists and radio. | [link](https://support.plex.tv/articles/plex-mixes/) | 2026-12-01 | Planned |
| B168 | 3 | Feature | Medium | Open Plex Discover titles in Plex | Spotlight titles outside the library open in Plex itself; needs PlxNative's author (library titles already open in PlxNative). | [link](https://github.com/plxnative/plx-native) | 2026-12-01 | Planned |
| B169 | 3 | Feature | Medium | Resume row from the TV's continue-watching data | A Spotlight row from LG's own continue-watching cards (Netflix and others); parked, the data is mostly ads. | [link](https://github.com/theshadillac/my-luma) | 2026-12-01 | Planned |

## 2. Stability, performance and platform

Keeps Lume from breaking, makes it faster, or works behind the scenes.

| # | Priority | Type | Risk | Name | Description | Example | Added | Status |
|---|---|---|---|---|---|---|---|---|
| B136 | 1 | Platform | Low | Automatic settings copy before restore and update | Keep a few settings copies on the TV, taken before each restore and each update, so a bad restore or upgrade can be undone from the list; report any settings a restore skipped. | [link](https://github.com/anned20/ember#backup--restore) | 2026-11-28 | Open |
| B06 | 2 | Stability | Medium | Crash guard back to LG Home | If Luma crashes 3 times in 5 minutes, Home falls back to LG's own home so the TV is never stuck. New code in the Home takeover path; do after the easy wins, with careful design. Also: [tvlauncher (3 crashes in a minute)](https://github.com/Mokto/tvlauncher). | [link](https://github.com/benosss/molakaz-tv) | 2026-11-19 | Open |
| B22 | 2 | Platform | Low | Diagnostics problem report | One "copy diagnostics" file with TV model, firmware, Luma version and last errors, secrets stripped. Helps when updater or Home takeover misbehaves. Also: [CleanFrame start timeline](https://github.com/TheLord83/CleanFrame-webos/commit/5b113a7). | [link](https://github.com/SikeXML/glasshouse-dock) | 2026-11-20 | Open |
| B61 | 2 | Performance | Low | Upstream: fewer app-list requests, no "Opening" toast | Home asks for the app list once per press instead of twice, and the "Opening" toast is gone on TV (v3.7–3.8). Decision 2026-11-20: take the request reduction only; keep the "Opening" toast. | [link](https://github.com/ecklf/lg-luma/releases/tag/v3.8.0) | 2026-11-20 | Open |
| B110 | 2 | Performance | Medium | Paint Home from cache at boot | Show the cached favourites and inputs right away while the app list and input status load in parallel. Check first whether Lume already does this. | [link](https://github.com/Mokto/tvlauncher/commit/fad53f4) | 2026-11-25 | Open |
| B155 | 2 | Stability | Low | Phone upload not cut off by ambient | If ambient or the screensaver starts while a phone is mid-upload, keep the upload link alive until the phone has been quiet a few minutes instead of closing it with the dialog. | [link](https://github.com/RYUJIN-ISO/lg-tv-home/commit/bea7724) | 2026-11-29 | Open |
| B159 | 2 | Stability | Low | Upstream: updater keeps a restored Home takeover | After an update re-enables Home takeover, a second redundant launch could fail and roll the takeover back; upstream drops that line, and Lume's tv/self-update.sh still has it. | [link](https://github.com/ecklf/lg-luma/commit/dc8f139) | 2026-11-30 | Open |
| B163 | 2 | Platform | Low | Clear cached icons of removed apps | Each time the app list loads, delete saved icon files for apps that are no longer installed, but never when the list comes back empty. | [link](https://github.com/ViieeS/mytvlauncher/commit/cdb64c2) | 2026-12-01 | Open |
| B170 | 2 | Platform | Low | Remove the old Luma app | Uninstall the original Luma (com.ecklf.luma) still installed beside Lume. | [link](https://github.com/ecklf/lg-luma) | 2026-12-01 | Planned |
