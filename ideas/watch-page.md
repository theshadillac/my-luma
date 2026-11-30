# Spotlight: discovery, recommendations and trending

Status: stage 1 released as Lume 1.3.0 (2026-11-27). Named Spotlight by Stephen. Planned 2026-11-27. Stephen approved storing a Plex token and a TMDB key on the TV (0600 files, like the Unsplash key; never in chats, logs or the repo).

## Idea
The app drawer gets its tab switcher back: Apps | Spotlight. Spotlight shows what is new, trending and worth watching across Stephen's services and Plex. Opt-in; Home untouched.

## Services (Stephen, 2026-11-27)
Main: YouTube TV, Plex, Netflix, Apple TV, Prime Video. Occasionally: Disney+, BritBox.
Wanted too: what's trending on network TV (he has YouTube TV).

## Data sources
- Plex (local, no internet): the server's hubs (continue watching, on deck, recently added, recommendations). Needs the X-Plex-Token. Server found by GDM discovery on the LAN, with a manual address as fallback.
- TMDB (internet, free key, attribution in Settings > About): trending movies and TV (day/week), watch providers per region (US, JustWatch data) to tag and filter by Stephen's services; airing today / on the air for broadcast networks (ABC, CBS, NBC, FOX, PBS, The CW) for the YouTube TV row.
- Cache everything on the TV; offline shows the last results.

## Opening a card (what is realistic)
- Netflix, Apple TV, Prime, Disney+, BritBox, YouTube TV: no public deep links into a title for third-party launchers on webOS. Opening a card opens the app; the card can show the title so it is easy to search.
- YouTube (not YouTube TV) accepts contentTarget "v=<id>" (trailers could open in YouTube).
- Plex for LG: external deep links reported as unsupported (Plex forum, Home Assistant). Test on the TV before promising; otherwise open Plex.

## Stages
1. Plex rows: Continue watching, Recently added, On deck. Tab switcher, poster cache, phone-page fields for the Plex token (and server address if discovery fails).
2. TMDB rows: Trending this week (filtered to his services, with service badges), New on network TV (YouTube TV).
3. Polish: hero banner with backdrop art, offline state, maybe "Leaving soon"/"New on <service>".

## Principles check
Opt-in (1, 4); posters lazy-loaded and cached, page built only when opened (2); two new secrets on the TV only, approved (5); Home untouched, page can be switched off (6).

## Stage 1 as built (1.3.0)
- Settings > App drawer > Spotlight tab (off by default). Tabs centred at the top of the drawer.
- Rows: Continue watching (on deck with progress), Up next (rest of on deck), Recently added. Posters 240x360 via /photo/:/transcode, cached in spotlight/ next to the wallpapers, pruned to what is shown.
- Server: phone-page address if given, else GDM. Token: phone page > Spotlight: Plex; plex-token and plex-server files, 0600.
- OK on a card opens Plex (cdp-30). Reload when shown after 5 minutes.
- Not yet tested against Stephen's real server.

## 1.3.1 and 1.4.0 (2026-11-27)
- 1.3.1: dark scrim behind Spotlight; "Drawer opens on: Apps / Spotlight".
- Stephen: Up next and Recently added not wanted; wants discovery like Plex's own home (trending, popular, top rated from his collection).
- Probed on the TV: discover.provider.plex.tv/hubs/sections/home answers for his token; each hub is a placeholder whose items come from its key, which 302-redirects to add his chosen services (aande, abc, amazon-prime-video, amc, appletv, disney-plus, max, hulu, nbc, netflix, paramount-network, paramount-plus, the-roku-channel, showtime, starz, sundance-now, vice-tv). Items: type movie/show/placeholder (ad tiles), thumb on image.tmdb.org or metadata-static.plex.tv. Per-service hubs carry "platform". Items don't name their service.
- 1.4.0 rows: Continue watching; Trending / Recommended / New on Your Services; Trending on <service>; Available on Your Services; Most Watchlisted This Week; Top rated (unwatched) and Most played in his libraries (library 1 movies, 2 and 7 TV). Service rows open the service app; others open Plex. TMDB key no longer needed for trending; only for network TV later.
- 1.4.1 log on the TV: all 14 rows load in about 1.5 s (the undrained redirect body was the three-row bug). Trending on Paramount+ came back empty.
- 1.4.3 (Stephen's picks): dropped trending on Paramount+, AMC, A&E and Most played in your library. Always asks for trend-netflix and trend-appletv even when Plex's home doesn't list them. NBC/ABC/CBS/FOX merged into "Trending on Network TV", which opens the app titled YouTube TV (Plex if not installed). Whether Plex serves trend-netflix, trend-appletv, trend-abc and trend-cbs is unconfirmed; the log line per key will tell.
- 1.6.0: per-card services from Plex Discover `/library/metadata/<id>/availabilities` (subscription/free only), Plex's logo as a corner badge, card opens the first installed service; networks open YouTube TV. Cached a day, 6 lookups at a time.
- 1.6.1 deep links, tested on the G5 (2026-11-29): Netflix `{"contentTarget":"m=https://www.netflix.com/title/<id>&source_type=4"}` opens the title page; Prime `{"contentTarget":"amzn1.dv.gti.<uuid>","source":"lg"}` opens the title after the profile picker; Apple TV `{"contentTarget":"https://tv.apple.com/us/movie|show/<slug>/<umc id>"}` opens movies and shows (Manus said shows fail; they work here). Ids come from Plex's web links. Disney+ (`page=play&id=<uuid>&distributionPartner=lg`, episodes only per Manus) and Max untested. Manus report: manus-mcp results 2026-11-29-lg-webos-deep-links (66 credits). Idea for later: LG getAllContents (Continue watching cards with ready deep links).
- 1.6.2: Plex lists Apple TV twice ("apple-tv" with an Amazon link, "appletv" with tv.apple.com); keep the one whose link opens the title. Cards with no service are Plex titles: gold Plex chevron badge, open Plex (row-service fallback removed).
- 1.6.3: Continue watching = onDeck with lastViewedAt in the last 28 days (Stephen: start at 4 weeks). Unknown Plex home hubs (seasonal, e.g. "Santa's Nice List") show after Trending on Your Services; trailers excluded.
- LG getAllContents on the G5 (2026-11-29): ~159 cards, mostly promos; real Continue watching only from Netflix (2, with full deep-link contentId) and Prime (2, look like recommendations), plus an LG Channels card. No Plex/YouTube TV/Apple. Resume row from LG parked; Plex deep-link format still unknown.
- 1.6.4 (Home, not Spotlight): "Dim other apps" setting; tile-lift bounce fixed (old tile dropped a frame before tick, then popped back).
- 1.7.0: PlxNative (com.beb.plxnative) launch links, tested on the G5 (One Piece episode from onDeck opened): `{"id":"com.beb.plxnative","params":{"plex":{"ratingKey":"<n>","action":"open|play"}}}` (docs/launch-links.md in plxnative/plx-native). Library titles only (numeric ratingKey). Continue watching plays; other library rows open the page. Badge: PlxNative's installed icon.
- 1.8.0: row chooser (Settings → App drawer → Spotlight rows, and a button beside the tabs). Rows have ids (hubIdentifier or lume.*); hidden rows not fetched; DEFAULT_HIDDEN replaces the old skips (+ Most played). New rows start on, placed after their predecessor in Lume's order (state::arrange). Reorder: Right picks up, Up/Down move, OK/Left/Right drop.
- 1.9.0: Showcase layout (Spotlight layout: Rows / Showcase). Hub items carry art (TMDB original → w1280), tagline, contentRating, duration, audienceRating, year; no summary (fetched per chosen card from discover /library/metadata/<key>). Details for chosen card, neighbours and the card below, once each; newest 60 art files kept (spotlight-art/).
- 1.9.1: service rows only open their own service (Trending on Peacock → Peacock; networks' row → network via YouTube TV), else Plex title. Other services (Peacock, Hulu, Paramount+, Max, Crunchyroll) recognised for their own rows. Showcase hides rows above the chosen one.
- 1.9.2: Discover titles matched on the user's server by guid (`/library/all?guid=plex://show/<discover key>`; tested on the G5, One Piece → 49104). General rows: user's copy (PlxNative) first; service rows: service, then user's copy, then Plex. Cached a day with offers (spotlight-offers-4.json).
- Open: Stephen asked for "sorting the rows" (1.8.0 has reordering; asked whether he means sorting titles within a row).
