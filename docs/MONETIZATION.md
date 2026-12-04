# Monetization model

Last updated: 2026-12-04. Monetization is 100% subscriptions. Advertising is
permanently off the table: Google rejects the root domain clerely.fr, so no
subdomain will ever be AdSense-eligible. House ads (self-promo Plus banners)
stay permanent for free accounts.

## Plans

| | Free | Plus 4.99 EUR/mo | Pro 29 EUR/mo |
|---|---|---|---|
| Gameplay (rooms, duels, minigames, daily) | unlimited | unlimited | unlimited |
| Room player cap (live presence) | 10 | 30 | unlimited |
| Daily archive (30 days replay + streak repair) | no | yes | yes |
| Advanced stats on profile | no | yes | yes |
| Daily revive | no | 1/day | 1/day |
| Custom tag, crown, chat reactions | no | yes | yes |
| House promo banners | yes | no | no |
| Rooms / playlists / tracks creation | 2 / 3 / 50 | unlimited | unlimited |

## Room player cap (the hard wall, Kahoot model)

- Enforced in `crates/blindall-api/src/rooms.rs` `show()` endpoint: returns
  409 `{"error":"room_full","cap":X,"count":Y}` when live presence reaches
  the cap for the host's plan.
- Presence: Redis ZSET `room:{id}:members_z` with unix timestamp scores,
  entries older than 90s pruned. Cap constants in
  `crates/blindall-api/src/limits.rs`.
- Never blocked regardless of cap: room owner, moderators, admins, users
  with an existing participation record (rejoining after a network drop is
  always possible).
- Platform rooms exempt: the demo room and the 33 official SEO rooms
  (`crates/blindall-api/src/official_seo.rs`).
- Frontend: dedicated full-room error page in `web/src/pages/room_show.rs`
  with Plus hint and retry.
- Only new joins are gated. Joining a room stays free for everyone; the
  host pays for capacity.

## Daily archive (Plus)

- `GET /api/v1/daily-challenge?day=YYYY-MM-DD` accepts a past date for
  entitled users; free users get 403.
- `GET /api/v1/daily-challenge/archive` lists the last 30 days with
  completion state.
- Questions generate on demand per (day, game_type) in `minigame_daily`.
- Streak repair emerges naturally: the streak query counts consecutive
  complete days, so completing a missed day in the archive merges runs.
  Protection through activity, stronger than a passive freeze.
- Frontend: archive strip navigator in DailyPage
  (`web/src/pages/duels.rs`), completed days highlighted, free users see
  a teaser linking to /premium.

## Advanced stats (Plus)

- `GET /api/v1/stats/me` in `crates/blindall-api/src/profiles.rs`:
  correct answers, average answer time, rounds, total points, daily
  aggregates, per-minigame breakdown. Free users get 403.
- Rendered on the profile page only on one's own profile
  (`web/src/pages/profile.rs`), teaser for free users.

## Perk plumbing

- `PLUS_PERKS` in `crates/blindall-api/src/payments.rs` is the source of
  truth for entitlements. Plans are rows in `user_subscriptions`.
- Webhook: Stripe, signature verified in `verify_stripe_signature`.

## Funnel measurement (for the ad campaign)

14 events collected through `POST /api/v1/events` into `funnel_events`
(13-month retention, purged hourly by the sweeper):

- Play branch: home_viewed, room_card_clicked, guest_created, room_joined,
  room_join_failed, audio_unlocked, first_answer_submitted, round_completed
- Account branch: register_started, register_completed
- Revenue branch: premium_clicked, checkout_completed
- Creation branch: room_created, first_room_started

UTM captured first-touch. Admin dashboard (`/admin`) shows the 4 branches
with distinct visitor counts and UTM source breakdown.

### Campaign tracking

Tag every link you post with UTM parameters:

```
https://blindallmusic.clerely.fr/?utm_source=tiktok&utm_medium=social&utm_campaign=launch
https://blindallmusic.clerely.fr/?utm_source=instagram&utm_medium=social&utm_campaign=launch
https://blindallmusic.clerely.fr/?utm_source=facebook&utm_medium=social&utm_campaign=launch
```

The admin dashboard UTM card will then show exactly which network brings
visitors, and the funnel shows where they drop off (room entry, audio
unlock, first answer, registration, checkout).

### What to watch in the first weeks

- room_join_failed spikes: could mean caps hit (good sign, means viral
  rooms) or friction bugs
- guest_created -> audio_unlocked rate: the critical first-game activation
- register_completed / home_viewed: target > 30% per GTM.md
- checkout_completed / register_completed: target > 2% per GTM.md
