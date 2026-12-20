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
- 2026-12-08: Scout finds decided: B181 and B183 done in Lume 1.20.1; B188 kept as 2 (never happened on the TV) and B184 kept as 2 (measure first); B179 folded into B06; B177 archived. Lume 1.20.0 added app updates for PlxNative and Nuvio Native.
- 2026-12-14: Scout finds decided: B193, B196, B198 and B199 done in Lume 1.23.0 (B198 is the default, not a setting; resting drops take one small step a minute so nothing sits still on the OLED). B191 and B197 still waiting.

## New from the scout

New finds rated 1 or 2, waiting for Stephen to keep (moves into a table below) or archive.

| # | Priority | Type | Risk | Name | Description | Example | Added | Status |
|---|---|---|---|---|---|---|---|---|
| B191 | 2 | Feature | Low | Rename app tiles | Hold OK on an app tile (favourites row or drawer) for Rename; an empty name puts back the app's own. Lume already keeps custom names for inputs, so this extends that map to apps and includes it in settings backup. Changing icons left out (2026-11-24: no icon pipeline rework). | [link](https://github.com/Seagey/couch-tv/commit/0c151cc) | 2026-12-09 | New |
| B197 | 2 | Platform | Low | Log slow frames and slow saves | Write a line to Lume's log when one pass of the UI thread takes 250 ms or more (with page and focus), when saving preferences takes 125 ms or more, or when a picture is decoded on the UI thread in 100 ms or more. Logging only; finds hitches before Stephen notices them and tells whether B62-style worker decoding is ever needed. Also: [Splendid adds the frame's text and icon triangle counts to its timing lines, so a drawing change can be judged by more than milliseconds](https://github.com/Scoty/Splendid/commit/4758350). | [link](https://github.com/Scoty/Splendid/commit/2c5af50) | 2026-12-11 | New |
| B219 | 2 | Platform | Low | Notice a wrong TV clock | At start and on each return to the front, if the TV's clock is earlier than the date this Lume version was built, write it to Lume's log and show one quiet line in Settings (not on Home) saying the TV clock looks wrong. A clock stuck in the past makes every HTTPS request fail its certificate check (updater, weather, Unsplash, Plex, Seerr) and puts ambient, day/night wallpapers and holidays on the wrong time. Offline check; nothing changes the clock (rule 9). | [link](https://github.com/DanDo385/lg/commit/3775599) | 2026-12-17 | New |
| B222 | 2 | Stability | Low | Try a failed settings save again | Today a failed preferences save shows "savedError" once and the change lives only in memory until the next save. Instead, try again 30 s later with the settings as they are then (skipped if a newer save already worked), and once more when Lume goes behind an app or closes. Keeps the existing atomic write; no new setting. | [link](https://github.com/dotnetdork/BespokeUI/commit/d07b4e1) | 2026-12-18 | New |
| B229 | 1 | Performance | Medium | Letter outlines sized for the screen | Lume flattens every letter once, precise enough for 256 px letters, and uses that outline at every size, so most triangles in Home's 18-33 px text are smaller than a pixel. Keep four detail classes (32, 64, 128, 256 px per em) and use the smallest one at least as big as the text is drawn; the glyph and text-run caches are keyed by class too. Same 0.15 px accuracy as today. In Splendid (a Luma fork with Lume's same font.rs line) this cut Home's text triangles from about 50,000 to 28,000 a frame; on the TV text and icons were about a third of the frame. Measure on the G5 first. | [link](https://github.com/Scoty/Splendid/commit/85a6ce8) | 2026-12-20 | New |
| B231 | 2 | Stability | Medium | Upstream: Lume tile opens the running Home, also on Full Home and TV Inputs | Opening Lume from its tile while it is already Home should switch to that copy, not start a second one writing the same preferences. Lume's redirect_to_home checks the Home marker and /var/run, but not the marker in LG's Full Home manifest (com.webos.app.fullhome), and a launch from TV Inputs runs jailed with its own /var/run, so it sees neither. lg-luma #487 adds the Full Home marker and, as a last resort, asks the Homebrew Channel for the host's marker with an 800 ms limit. Take the redirect part only; the Full Control origin retries in the same commit don't apply to Lume. Check on the G5 which marker its takeover writes. | [link](https://github.com/ecklf/lg-luma/commit/ab5e70b) | 2026-12-20 | New |

## 1. Features

Things you see or use on the TV.

| # | Priority | Type | Risk | Name | Description | Example | Added | Status |
|---|---|---|---|---|---|---|---|---|
| B16 | 1 | Feature | Low | Night amber ambient palette | At night, ambient clock switches to very dim amber-red; brighter morning view in set hours. Colours only, no picture changes. | [link](https://github.com/WMSDev1/TeleDash-Pro) | 2026-11-19 | Open |
| B162 | 2 | Feature | Medium | App list refreshes when apps are installed or removed | Listens for webOS app-list changes and re-reads the list once after 1.5 s of quiet, holding off while a menu is open, so a new app appears without "Refresh apps". Check first whether Lume already re-reads on each show. | [link](https://github.com/ViieeS/mytvlauncher/commit/b3c416c) | 2026-11-30 | Open |
| B164 | 2 | Feature | Medium | Auto shade under the clock on bright wallpapers | An optional "Auto" gradient level measures how bright the wallpaper is behind the clock once per picture and darkens only as much as needed to keep the text readable. Also: [lg-luma #374 Subtle photo-aware gradient](https://github.com/ecklf/lg-luma/pull/374). | [link](https://github.com/manishslal/TV-CleanSlate/commit/98856a0) | 2026-12-01 | Open |
| B166 | 2 | Feature | Medium | Spotify Connect for the music | Lume shows up as a speaker in the Spotify app (unofficial librespot; needs Premium). Experimental. | [link](https://github.com/librespot-org/librespot) | 2026-12-01 | Planned |
| B167 | 2 | Feature | Low | More music sources | Genre or decade mixes and artist radio from the Plex library (Plex Pass), beside library, playlists and radio. | [link](https://support.plex.tv/articles/plex-mixes/) | 2026-12-01 | Planned |
| B168 | 3 | Feature | Medium | Open Plex Discover titles in Plex | Spotlight titles outside the library open in Plex itself; needs PlxNative's author (library titles already open in PlxNative). | [link](https://github.com/plxnative/plx-native) | 2026-12-01 | Planned |
| B169 | 3 | Feature | Medium | Resume row from the TV's continue-watching data | A Spotlight row from LG's own continue-watching cards (Netflix and others); parked, the data is mostly ads. Also: [Splendid Continue watching across apps (records which app was in front to order cards)](https://github.com/Scoty/Splendid/commit/3cc7c2d). Also: [Splendid row follows the focused favourite](https://github.com/Scoty/Splendid/commit/5b02052). Also: [Splendid shows the Continue watching row only while its app is the focused favourite](https://github.com/Scoty/Splendid/commit/93a84fc). | [link](https://github.com/theshadillac/my-luma) | 2026-12-01 | Planned |

## 2. Stability, performance and platform

Keeps Lume from breaking, makes it faster, or works behind the scenes.

| # | Priority | Type | Risk | Name | Description | Example | Added | Status |
|---|---|---|---|---|---|---|---|---|
| B06 | 2 | Stability | Medium | Crash guard back to LG Home | If Luma crashes 3 times in 5 minutes, Home falls back to LG's own home so the TV is never stuck. New code in the Home takeover path; do after the easy wins, with careful design. Also: [tvlauncher (3 crashes in a minute)](https://github.com/Mokto/tvlauncher). Also: [clean-webos-launcher long-press HOME opens stock Home, 400 ms lease fail-safe](https://github.com/RealRayTan/clean-webos-launcher). Also: [cleanyourtv boot-unfinished guard keeps LG Home once after a boot that died mid-takeover](https://github.com/lasharor/cleanyourtv-WebOS/commit/d0a0f00). Also: [Splendid safety net: hold Home 1.5 s for LG Home, 5 presses for safe mode, a SAFE file on a USB stick](https://github.com/Scoty/Splendid/blob/3b1cc5c/docs/SAFETY-NET.md#getting-back-to-lg). Also: [Splendid last-known-good rollback (B179, folded in 2026-12-08): keep the last build that ran healthy and reinstall it if a new version crash-loops at start](https://github.com/Scoty/Splendid/blob/3b1cc5c/docs/SAFETY-NET.md#what-the-supervisor-watches). Also: [Better TV: press Home twice to stay on LG's own Home](https://github.com/davidgms/better-tv#what-you-get). | [link](https://github.com/benosss/molakaz-tv) | 2026-11-19 | Open |
| B22 | 2 | Platform | Low | Diagnostics problem report | One "copy diagnostics" file with TV model, firmware, Luma version and last errors, secrets stripped. Helps when updater or Home takeover misbehaves. Also: [CleanFrame start timeline](https://github.com/TheLord83/CleanFrame-webos/commit/5b113a7). Also: [cleanyourtv power-off diagnostics in its share log](https://github.com/lasharor/cleanyourtv-WebOS/commit/e50760b). Also: [tv-home power and CEC log (every power change with LG's reason and which HDMI device woke the TV)](https://github.com/astelmach20/tv-home#tv-home). Also: [Home+ About shows a compatibility report as a QR code to open on a phone](https://github.com/pbalazaar/home-plus/commit/1f3b556). Also: [BespokeUI keeps the last 100 events and errors, folds repeats onto one line and shows the last errors first at the next start](https://github.com/dotnetdork/BespokeUI/commit/c221287). | [link](https://github.com/SikeXML/glasshouse-dock) | 2026-11-20 | Open |
| B61 | 2 | Performance | Low | Upstream: fewer app-list requests, no "Opening" toast | Home asks for the app list once per press instead of twice, and the "Opening" toast is gone on TV (v3.7–3.8). Decision 2026-11-20: take the request reduction only; keep the "Opening" toast. | [link](https://github.com/ecklf/lg-luma/releases/tag/v3.8.0) | 2026-11-20 | Open |
| B110 | 2 | Performance | Medium | Paint Home from cache at boot | Show the cached favourites and inputs right away while the app list and input status load in parallel. Check first whether Lume already does this. Also: [Aurora 2.5.6 draws the stored dock and small cached icon previews at once while apps, inputs and settings load in parallel (measured 150 to 74 ms on a C4)](https://github.com/Kurrokin/aurora-tv-os/commit/11210aa). Also: [OSaka draws the app row from the last run's list before the TV answers, redraws only if the fresh list differs, and starts network work 1.5 s after the first frame](https://github.com/redbatred/osaka-tv#how-its-built). | [link](https://github.com/Mokto/tvlauncher/commit/fad53f4) | 2026-11-25 | Open |
| B188 | 2 | Stability | Medium | Home comes back on a slow power-on | webOS hides Home at standby and asks for it again at power-on. On another G5 that request came while the TV was still waking and was lost: black screen. Lume asks for its window once; if it has no focus after 3 s it restarts and switches off the quick Home return until the next version. Ask again each second first, and don't switch it off for a miss right after power-on. Check first whether /var/lib/luma-home/no-lifecycle exists on the TV. Also: [G4 Home wake black-screen fix](https://github.com/abdulaziz-1-1/G4-Home/blob/main/CHANGELOG.md#211). Also: [G4-Home 2.2.1 does not restart over an app or LG Home the user opened while the return check was pending](https://github.com/abdulaziz-1-1/G4-Home/blob/main/CHANGELOG.md#221). Also: [couch-tv forces a full redraw and clears its idle state when the screen comes back on after deep standby (Android, #442)](https://github.com/Seagey/couch-tv/commit/420ef5f). Also: [lg-luma #510 registers with webOS before loading pictures, widgets and GL, because webOS waits only about 3 s for Home after the last app closes (upstream does this only on its Home Chooser path; Lume registers as Home after the window and GL are up)](https://github.com/ecklf/lg-luma/commit/664b9f9). | [link](https://github.com/Scoty/Splendid/commit/23a14a1) | 2026-12-08 | Open (kept 2026-12-08 as 2: the no-lifecycle marker has never appeared on the TV) |
| B184 | 2 | Performance | Medium | Build for the TV's newer processor features (NEON) | Lume's Rust code is built for an old Cortex-A9 with NEON switched off. Splendid now builds for Cortex-A7 with NEON, which every webOS 6+ TV supports, for hardware division and more vector code. A one-line build change, but it affects all of Lume and Splendid gives no speed figures: measure start and wallpaper decode on the G5 first. | [link](https://github.com/Scoty/Splendid/commit/17d9079) | 2026-12-07 | Open (kept 2026-12-08: measure first) |
