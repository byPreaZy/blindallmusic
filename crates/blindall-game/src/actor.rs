use crate::events;
use crate::finalize;
use crate::store::{
    GameStore, GameTrack, PresenceStore, ProbeResult, RoomConfig, RoundRow, ScoreStore,
};
use blindall_core::scoring::{self, CheckOutcome, CheckRequest};
use blindall_realtime::Hub;
use blindall_redis::scores::TrackRecord;
use chrono::Utc;
use serde_json::{Value, json};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, Sleep, sleep_until};

pub enum RoomCommand {
    Start {
        user_id: Option<i64>,
    },
    Pause,
    Resume,
    Stop,
    NextTrack,
    CheckAnswer {
        user_id: i64,
        track_id: i64,
        text: String,
        client_words: Vec<String>,
        current_time: f64,
        reply: oneshot::Sender<CheckOutcome>,
    },
    TrackListened {
        user_id: i64,
        track_id: i64,
    },
    Buzz {
        user_id: i64,
        reply: oneshot::Sender<bool>,
    },
    BuzzVerdict {
        correct: bool,
        reply: oneshot::Sender<bool>,
    },
    UpdateConfig {
        cfg: RoomConfig,
    },
    /// Host toggles the end-of-night podium screen on the salon TV.
    SetPodium {
        visible: bool,
    },
    Snapshot {
        reply: oneshot::Sender<RoomSnapshot>,
    },
    Recover {
        round: RoundRow,
    },
    Shutdown,
}

#[derive(Debug, Clone)]
pub struct RoomSnapshot {
    pub room_id: i64,
    pub is_playing: bool,
    pub paused: bool,
    pub round: Option<RoundRow>,
    pub current_track: Option<GameTrack>,
    pub played_track_ids: Vec<i64>,
    /// Buzzer mode: a buzz awaits the host verdict. The salon must never
    /// flip to the answer reveal while this holds, the wall-clock track
    /// window is frozen by design.
    pub buzz_locked: bool,
    /// Who locked the buzz, so the salon can name them on screen.
    pub buzz_user_id: Option<i64>,
    /// Special-round modifier of the running round, if any.
    pub round_modifier: Option<String>,
    /// Track window after applying the modifier (lightning 5s, sprint half).
    pub effective_track_duration: u32,
    /// Host-triggered end-of-night podium overlay on the salon TV.
    pub podium_visible: bool,
}

enum Phase {
    Idle,
    Playing { ends_at: Instant },
    InterTrack { next_at: Instant },
    Paused { resume_in: ResumeKind },
    /// Buzzer mode: a player buzzed, the music clock is frozen while the
    /// host judges the oral answer. The deadline auto-rejects so a host
    /// who walks away never freezes the round for good.
    BuzzLocked { remaining: Duration, deadline: Instant },
    Finalizing { restart_at: Instant },
}

/// Buzz acceptance window for the current track. `Locked` carries the
/// buzzer and their reaction time so the verdict can score them.
enum BuzzState {
    Idle,
    Open,
    Locked { user_id: i64, elapsed: f64 },
}

/// Host validation timeout: beyond this the buzz is treated as wrong and
/// the music resumes, keeping the evening moving no matter what.
const BUZZ_VERDICT_TIMEOUT: Duration = Duration::from_secs(30);

/// Special rounds: the dramatic on-screen announcement holds the first
/// extract back by this long.
pub const MODIFIER_ANNOUNCE_SECS: u64 = 4;

/// Maps a uniform draw in [0,1) to a modifier: the top 75% is a normal
/// round, the remaining quarter splits evenly between the three modifiers.
fn draw_modifier(roll: f64) -> Option<&'static str> {
    if !(0.0..0.25).contains(&roll) {
        return None;
    }
    match (roll * 12.0) as usize {
        0 => Some("double_points"),
        1 => Some("lightning"),
        _ => Some("sprint"),
    }
}

#[derive(Clone, Copy)]
enum ResumeKind {
    Playing { remaining: Duration },
    InterTrack { remaining: Duration },
}

pub struct RoomActor {
    room: RoomConfig,
    round: Option<RoundRow>,
    phase: Phase,
    /// A transient store failure parked the chain, the timer is re-armed
    /// for a retry instead of leaving the round stuck is_playing forever.
    stalled: bool,
    current_track: Option<GameTrack>,
    buzz: BuzzState,
    /// Players who buzzed wrong on the current track, locked out until
    /// the next one. Cleared on every track start.
    buzz_excluded: std::collections::HashSet<i64>,
    /// Special-round draw source, random in production, fixed in tests.
    roll: Box<dyn FnMut() -> f64 + Send + Sync>,
    podium_visible: bool,
    store: Arc<dyn GameStore>,
    scores: Arc<dyn ScoreStore>,
    presence: Arc<dyn PresenceStore>,
    hub: Hub,
    photo_prefix: String,
    inbox: mpsc::Receiver<RoomCommand>,
    timer: Pin<Box<Sleep>>,
}

impl RoomActor {
    pub fn spawn(
        room: RoomConfig,
        store: Arc<dyn GameStore>,
        scores: Arc<dyn ScoreStore>,
        presence: Arc<dyn PresenceStore>,
        hub: Hub,
        photo_prefix: String,
    ) -> mpsc::Sender<RoomCommand> {
        Self::spawn_with_roll(room, store, scores, presence, hub, photo_prefix, None)
    }

    /// `forced_roll` replaces the random draw source (tests): the closure
    /// returns a value in [0,1) mapped by `draw_modifier`.
    pub fn spawn_with_roll(
        room: RoomConfig,
        store: Arc<dyn GameStore>,
        scores: Arc<dyn ScoreStore>,
        presence: Arc<dyn PresenceStore>,
        hub: Hub,
        photo_prefix: String,
        forced_roll: Option<Box<dyn FnMut() -> f64 + Send + Sync>>,
    ) -> mpsc::Sender<RoomCommand> {
        let (tx, rx) = mpsc::channel(256);
        let roll: Box<dyn FnMut() -> f64 + Send + Sync> =
            forced_roll.unwrap_or_else(|| Box::new(rand::random::<f64>));
        let mut actor = Self {
            room,
            round: None,
            phase: Phase::Idle,
            stalled: false,
            current_track: None,
            buzz: BuzzState::Idle,
            buzz_excluded: std::collections::HashSet::new(),
            roll,
            podium_visible: false,
            store,
            scores,
            presence,
            hub,
            photo_prefix,
            inbox: rx,
            timer: Box::pin(sleep_until(Instant::now() + Duration::from_secs(86400))),
        };
        tokio::spawn(async move { actor.run().await });
        tx
    }

    pub fn recover(&mut self, round: RoundRow) {
        self.round = Some(round);
        self.phase = Phase::InterTrack {
            next_at: Instant::now() + Duration::from_secs(2),
        };
        self.arm_timer();
    }

    async fn run(&mut self) {
        loop {
            tokio::select! {
                cmd = self.inbox.recv() => {
                    match cmd {
                        Some(c) => if self.handle(c).await { return; },
                        None => return,
                    }
                }
                _ = &mut self.timer => {
                    self.on_timer().await;
                }
            }
        }
    }

    fn arm_timer(&mut self) {
        let deadline = match &self.phase {
            Phase::Playing { ends_at } => *ends_at,
            Phase::InterTrack { next_at } => *next_at,
            Phase::Finalizing { restart_at } => *restart_at,
            Phase::BuzzLocked { deadline, .. } => *deadline,
            _ => Instant::now() + Duration::from_secs(86400),
        };
        self.timer.as_mut().reset(deadline);
    }

    fn park_timer(&mut self) {
        self.timer
            .as_mut()
            .reset(Instant::now() + Duration::from_secs(31_536_000));
    }

    /// A parked timer used to mean "stuck forever" (room counter frozen,
    /// autostart dead). Transient failures now retry in 5s through the
    /// InterTrack phase; `stalled` tells snapshots/start_round the round
    /// exists but isn't progressing.
    fn stall_and_retry(&mut self) {
        self.stalled = true;
        self.phase = Phase::InterTrack {
            next_at: Instant::now() + Duration::from_secs(5),
        };
        self.arm_timer();
    }

    async fn handle(&mut self, cmd: RoomCommand) -> bool {
        match cmd {
            RoomCommand::Start { user_id } => self.start_round(user_id).await,
            RoomCommand::Pause => self.pause().await,
            RoomCommand::Resume => self.resume().await,
            RoomCommand::Stop => self.stop().await,
            RoomCommand::NextTrack => {
                if matches!(self.phase, Phase::Playing { .. }) {
                    self.on_track_end().await;
                }
            }
            RoomCommand::CheckAnswer {
                user_id,
                track_id,
                text,
                client_words,
                current_time,
                reply,
            } => {
                let out = self
                    .check_answer(user_id, track_id, text, client_words, current_time)
                    .await;
                let _ = reply.send(out);
            }
            RoomCommand::TrackListened { user_id, track_id } => {
                self.track_listened(user_id, track_id).await;
            }
            RoomCommand::Buzz { user_id, reply } => {
                let _ = reply.send(self.on_buzz(user_id).await);
            }
            RoomCommand::BuzzVerdict { correct, reply } => {
                let _ = reply.send(self.on_buzz_verdict(correct).await);
            }
            RoomCommand::UpdateConfig { cfg } => self.room = cfg,
            RoomCommand::SetPodium { visible } => {
                self.podium_visible = visible;
                self.broadcast_public_state().await;
            }
            RoomCommand::Snapshot { reply } => {
                let _ = reply.send(RoomSnapshot {
                    room_id: self.room.id,
                    is_playing: self
                        .round
                        .as_ref()
                        .map(|r| r.is_playing && !self.stalled)
                        .unwrap_or(false),
                    paused: matches!(self.phase, Phase::Paused { .. }),
                    round: self.round.clone(),
                    current_track: self.current_track.clone(),
                    played_track_ids: self.played_track_ids(),
                    buzz_locked: matches!(self.buzz, BuzzState::Locked { .. }),
                    buzz_user_id: match self.buzz {
                        BuzzState::Locked { user_id, .. } => Some(user_id),
                        _ => None,
                    },
                    round_modifier: self.round.as_ref().and_then(|r| r.modifier.clone()),
                    effective_track_duration: self.effective_track_duration(),
                    podium_visible: self.podium_visible,
                });
            }
            RoomCommand::Recover { round } => self.recover(round),
            RoomCommand::Shutdown => return true,
        }
        false
    }

    fn played_track_ids(&self) -> Vec<i64> {
        self.round
            .as_ref()
            .map(|r| {
                let end = (r.current - 1).clamp(0, r.tracks.len() as i64) as usize;
                r.tracks[..end].to_vec()
            })
            .unwrap_or_default()
    }

    /// Track window after applying the running round's modifier.
    fn effective_track_duration(&self) -> u32 {
        match self.round.as_ref().and_then(|r| r.modifier.as_deref()) {
            Some("lightning") => self.room.track_duration.min(5),
            Some("sprint") => (self.room.track_duration / 2).max(5),
            _ => self.room.track_duration,
        }
    }

    fn score_multiplier(&self) -> f64 {
        match self.round.as_ref().and_then(|r| r.modifier.as_deref()) {
            Some("double_points") => 2.0,
            _ => 1.0,
        }
    }

    // ---- round lifecycle -------------------------------------------------

    async fn start_round(&mut self, user_id: Option<i64>) {
        if let Some(r) = &self.round {
            if r.is_playing && !r.tracks.is_empty() && r.finished_at.is_none() && !self.stalled {
                return;
            }
        }

        // A stalled round (dead in the water after a store failure) blocks
        // restart: the row still has is_playing=true, so PHP-style callers
        // checking the flag never send Start again. Close it out first.
        if let Some(r) = &self.round {
            if r.finished_at.is_none() && self.stalled {
                let now = Utc::now();
                let _ = self.store.finish_round(r.id, now).await;
                let _ = self.store.set_room_playing(self.room.id, false).await;
                if let Some(r) = self.round.as_mut() {
                    r.is_playing = false;
                    r.finished_at = Some(now);
                }
            }
        }
        self.stalled = false;

        let tracks = match self.store.pick_tracks(&self.room).await {
            Ok(t) => t,
            Err(e) => {
                tracing::error!(room = self.room.id, error = %e, "pick_tracks failed");
                self.stall_and_retry();
                return;
            }
        };

        // Special rounds: ~1 in 4 rounds draw a modifier, persisted on the
        // round row so a mid-round server restart keeps coherent timing.
        let modifier = if self.room.special_rounds && !tracks.is_empty() {
            draw_modifier((self.roll)())
        } else {
            None
        };

        let round_id = if let Some(r) = &self.round {
            if r.tracks.is_empty() && r.finished_at.is_none() {
                r.id // PHP reuses an empty round row if present
            } else {
                match self
                    .store
                    .create_round(self.room.id, user_id, &tracks, modifier)
                    .await
                {
                    Ok(id) => id,
                    Err(e) => {
                        tracing::error!(room = self.room.id, error = %e, "create_round failed");
                        self.stall_and_retry();
                        return;
                    }
                }
            }
        } else {
            match self
                .store
                .create_round(self.room.id, user_id, &tracks, modifier)
                .await
            {
                Ok(id) => id,
                Err(e) => {
                    tracing::error!(room = self.room.id, error = %e, "create_round failed");
                    self.stall_and_retry();
                    return;
                }
            }
        };

        if tracks.is_empty() {
            let _ = self.store.finish_round(round_id, Utc::now()).await;
            let _ = self.store.set_room_playing(self.room.id, false).await;
            self.round = Some(RoundRow {
                id: round_id,
                room_id: self.room.id,
                tracks: vec![],
                current: 0,
                is_playing: false,
                finished_at: Some(Utc::now()),
                current_track_started_at: None,
                modifier: None,
            });
            let room_v = self.room_payload().await;
            self.broadcast(
                "RoundFinished",
                events::round_finished(self.round.as_ref().unwrap(), &room_v, json!([]), json!([])),
            )
            .await;
            self.broadcast_public_state().await;
            tracing::warn!(room = self.room.id, "no tracks : round aborted");
            self.stall_and_retry();
            return;
        }

        let _ = self.store.set_room_playing(self.room.id, true).await;
        self.round = Some(RoundRow {
            id: round_id,
            room_id: self.room.id,
            tracks,
            current: 0,
            is_playing: true,
            finished_at: None,
            current_track_started_at: None,
            modifier: modifier.map(str::to_string),
        });

        let room_v = self.room_payload().await;
        self.broadcast(
            "RoundStarted",
            events::round_started(self.round.as_ref().unwrap(), &room_v),
        )
        .await;
        self.broadcast_public_state().await;

        if let Some(m) = modifier {
            // Dramatic pause: the TV and the pads announce the special round
            // for a few seconds before the first extract starts.
            let payload = json!({
                "room_id": self.room.id,
                "round_id": round_id,
                "modifier": m,
                "duration_secs": MODIFIER_ANNOUNCE_SECS,
            });
            self.broadcast("RoundModifierAnnounced", payload.clone()).await;
            self.broadcast_public("SalonModifierAnnounced", payload).await;
            self.phase = Phase::InterTrack {
                next_at: Instant::now() + Duration::from_secs(MODIFIER_ANNOUNCE_SECS),
            };
            self.arm_timer();
        } else {
            self.play_next_track().await;
        }
    }

    async fn play_next_track(&mut self) {
        loop {
            let Some(round) = self.round.as_mut() else {
                self.park_timer();
                return;
            };
            if round.finished_at.is_some() {
                self.park_timer();
                return;
            }
            let idx = round.current as usize;
            if idx >= round.tracks.len() {
                self.stop().await;
                return;
            }
            let track_id = round.tracks[idx];

            if let Err(e) = self.store.advance_round(round.id, Utc::now()).await {
                tracing::error!(round = round.id, error = %e, "advance_round failed");
                self.stall_and_retry();
                return;
            }
            let round = self.round.as_mut().unwrap();
            round.current += 1;
            round.current_track_started_at = Some(Utc::now());

            let track = match self.store.load_track(track_id).await {
                Ok(Some(t)) => t,
                Ok(None) => {
                    tracing::error!(track_id, "track not found : skipping");
                    continue; // PHP: recursive playNextTrack()
                }
                Err(e) => {
                    tracing::error!(track_id, error = %e, "load_track failed");
                    self.stall_and_retry();
                    return;
                }
            };

            if !track.skips_probe() {
                let probe = match &track.audio {
                    None => {
                        tracing::info!(track_id, "missing audio url : skipping");
                        ProbeResult::Dead
                    }
                    Some(url) => match self.store.probe_audio(url).await {
                        ProbeResult::Alive => ProbeResult::Alive,
                        ProbeResult::Dead => {
                            tracing::info!(track_id, "audio probe 404 : deleting");
                            ProbeResult::Dead
                        }
                        ProbeResult::Transient => {
                            // Provider outage / rate-limit / blocked IP -
                            // retry in 5s WITHOUT deleting the track (a
                            // transient ban must not vacuum the catalogue).
                            tracing::warn!(track_id, "audio probe transient failure : retrying later");
                            self.stall_and_retry();
                            return;
                        }
                    },
                };
                if probe == ProbeResult::Dead {
                    let store = self.store.clone();
                    let hub = self.hub.clone();
                    tokio::spawn(async move {
                        let Ok(notified) = store.delete_track(track_id, None).await else {
                            return;
                        };
                        for n in notified {
                            hub.broadcast(
                                &format!("user:{}", n.user_id),
                                "Illuminate\\Notifications\\Events\\BroadcastNotificationCreated",
                                serde_json::json!({
                                    "id": n.notification_id,
                                    "type": "App\\Notifications\\TrackDeleted",
                                    "notifiable_type": "App\\Models\\User",
                                    "notifiable_id": n.user_id,
                                    "data": n.data,
                                }),
                                None,
                            )
                            .await;
                        }
                    });
                    continue;
                }
            }

            self.stalled = false;
            let started_instant = Instant::now();
            let started_at = Utc::now();
            if let Some(round) = self.round.as_mut() {
                round.current_track_started_at = Some(started_at);
            }
            self.current_track = Some(track.clone());
            let room_v = self.room_payload().await;
            let payload = events::track_played(self.round.as_ref().unwrap(), &room_v, &track);
            self.broadcast("TrackPlayed", payload).await;
            if let Some(round_id) = self.round.as_ref().map(|r| r.id) {
                if let Err(e) = self.store.mark_track_started(round_id, started_at).await {
                    tracing::warn!(round = round_id, error = %e, "mark_track_started failed");
                }
            }
            let (idx, total) = self
                .round
                .as_ref()
                .map(|r| (r.current, r.tracks.len() as i64))
                .unwrap_or((0, 0));
            self.broadcast_public(
                "SalonTrackStarted",
                events::salon_track_started(
                    &track,
                    Utc::now(),
                    self.effective_track_duration(),
                    idx,
                    total,
                ),
            )
            .await;
            self.broadcast_public_state().await;

            if self.room.buzzer_mode {
                self.buzz = BuzzState::Open;
                self.buzz_excluded.clear();
            } else {
                self.buzz = BuzzState::Idle;
            }
            self.phase = Phase::Playing {
                ends_at: started_instant
                    + Duration::from_secs(self.effective_track_duration() as u64),
            };
            self.arm_timer();
            return;
        }
    }

    async fn pause(&mut self) {
        let now = Instant::now();
        let resume_in = match self.phase {
            Phase::Playing { ends_at } => ResumeKind::Playing {
                remaining: ends_at.saturating_duration_since(now),
            },
            Phase::InterTrack { next_at } => ResumeKind::InterTrack {
                remaining: next_at.saturating_duration_since(now),
            },
            _ => return,
        };
        if let Some(r) = self.round.as_mut() {
            r.is_playing = false;
        }
        self.phase = Phase::Paused { resume_in };
        self.arm_timer();
        self.broadcast("TrackPaused", json!({"room_id": self.room.id}))
            .await;
    }

    async fn resume(&mut self) {
        let now = Instant::now();
        self.phase = match self.phase {
            Phase::Paused {
                resume_in: ResumeKind::Playing { remaining },
            } => Phase::Playing {
                ends_at: now + remaining,
            },
            Phase::Paused {
                resume_in: ResumeKind::InterTrack { remaining },
            } => Phase::InterTrack {
                next_at: now + remaining,
            },
            _ => return,
        };
        if let Some(r) = self.round.as_mut() {
            r.is_playing = true;
        }
        self.arm_timer();
        self.broadcast("TrackResumed", json!({"room_id": self.room.id}))
            .await;
    }

    async fn stop(&mut self) {
        if self
            .round
            .as_ref()
            .map(|r| r.finished_at.is_some())
            .unwrap_or(true)
        {
            return; // PHP: stop is idempotent via finished_at
        }
        // PHP parity: RoundController@stop broadcasts TrackEnded so players
        // see the answers of the track interrupted mid-play.
        if matches!(self.phase, Phase::Playing { .. }) {
            if let (Some(round), Some(track)) = (self.round.as_ref(), self.current_track.as_ref()) {
                let payload = events::track_ended(
                    round,
                    self.room.pause_between_tracks,
                    Some(events::track_playlist_payload(track)),
                    None,
                    Utc::now(),
                );
                self.broadcast("TrackEnded", payload).await;
                self.broadcast_public("SalonTrackEnded", events::salon_track_ended(track, None))
                    .await;
            }
        }
        let round = self.round.as_mut().unwrap();
        let now = Utc::now();
        round.is_playing = false;
        round.finished_at = Some(now);
        let round_id = round.id;
        let mut payload = events::round_payload(round);
        // PHP emits {round_id}, keep the alias alongside the full payload.
        payload["round_id"] = json!(round_id);
        let _ = self.store.finish_round(round_id, now).await;
        let _ = self.store.set_room_playing(self.room.id, false).await;

        self.broadcast("RoundFinalizing", payload).await;
        self.broadcast_public_state().await;

        finalize::spawn(
            round_id,
            self.room.clone(),
            self.store.clone(),
            self.scores.clone(),
            self.hub.clone(),
            self.presence.clone(),
            self.photo_prefix.clone(),
        );

        self.phase = Phase::Finalizing {
            restart_at: Instant::now() + Duration::from_secs(self.room.pause_between_rounds as u64),
        };
        self.arm_timer();
    }

    async fn on_timer(&mut self) {
        match self.phase {
            Phase::Playing { .. } => {
                if self.round.as_ref().map(|r| r.is_playing).unwrap_or(false) {
                    self.on_track_end().await;
                } else {
                    self.park_timer();
                }
            }
            Phase::InterTrack { .. } => {
                // PHP parity: playNextTrack chains unconditionally, a round
                // always plays its full track list. Audience only gates the
                // post-round autostart restart (subscriptions > 0), so a
                // REST-only poller or a player whose WS dropped in a tunnel
                // sees the round progress instead of a dead room.
                self.play_next_track().await;
            }
            Phase::Finalizing { .. } => {
                if self.room.is_autostart
                    && self
                        .hub
                        .channel_conn_count(&events::room_channel(self.room.id))
                        .await
                        > 0
                {
                    self.start_round(None).await;
                } else {
                    self.phase = Phase::Idle;
                    self.round = None;
                    self.arm_timer();
                }
            }
            Phase::BuzzLocked { .. } => {
                // Verdict timeout expired: treat as a wrong answer so the
                // evening never stalls on a distracted host.
                self.reject_buzz().await;
            }
            // Idle / Paused: nothing to do, but RE-ARM the timer, a fired
            // Sleep stays Ready forever, so returning without re-arming
            // would busy-loop the actor at 100% CPU.
            _ => self.arm_timer(),
        }
    }

    async fn on_track_end(&mut self) {
        let Some(round) = self.round.as_ref() else {
            return;
        };
        let is_last = round.current as usize >= round.tracks.len();

        let next_id = if !is_last {
            Some(round.tracks[round.current as usize])
        } else {
            None
        };
        let next_track = match next_id {
            Some(id) => self.store.load_track(id).await.ok().flatten(),
            None => None,
        };
        let finished_payload = self
            .current_track
            .as_ref()
            .map(events::track_playlist_payload);

        let payload = events::track_ended(
            round,
            self.room.pause_between_tracks,
            finished_payload,
            next_track.as_ref(),
            Utc::now(),
        );
        self.broadcast("TrackEnded", payload).await;
        if let Some(t) = self.current_track.as_ref() {
            let next_at = if is_last {
                None
            } else {
                Some(Utc::now() + chrono::Duration::seconds(self.room.pause_between_tracks as i64))
            };
            self.broadcast_public("SalonTrackEnded", events::salon_track_ended(t, next_at))
                .await;
        }

        if is_last {
            self.play_next_track().await;
        } else {
            self.phase = Phase::InterTrack {
                next_at: Instant::now()
                    + Duration::from_secs(self.room.pause_between_tracks as u64),
            };
            self.arm_timer();
        }
    }

    // ---- buzzer mode ------------------------------------------------------

    async fn on_buzz(&mut self, user_id: i64) -> bool {
        if !self.room.buzzer_mode || self.buzz_excluded.contains(&user_id) {
            return false;
        }
        let ends_at = match self.phase {
            Phase::Playing { ends_at } => ends_at,
            _ => return false,
        };
        if !matches!(self.buzz, BuzzState::Open) {
            return false;
        }
        let elapsed = self
            .round
            .as_ref()
            .and_then(|r| r.current_track_started_at)
            .map(|s| (Utc::now() - s).num_milliseconds() as f64 / 1000.0)
            .unwrap_or(0.0);
        let remaining = ends_at.saturating_duration_since(Instant::now());
        self.buzz = BuzzState::Locked { user_id, elapsed };
        self.phase = Phase::BuzzLocked {
            remaining,
            deadline: Instant::now() + BUZZ_VERDICT_TIMEOUT,
        };
        self.arm_timer();
        let (name, photo) = self
            .store
            .players_info(&[user_id])
            .await
            .ok()
            .and_then(|m| m.get(&user_id).map(|p| (p.name.clone(), p.photo.clone())))
            .unwrap_or_else(|| (String::new(), None));
        let photo_url = events::resolve_photo_url(&self.photo_prefix, photo.as_deref(), &name);
        self.broadcast(
            "BuzzLocked",
            json!({
                "room_id": self.room.id,
                "user_id": user_id,
                "name": name,
                "photo_url": photo_url,
                "elapsed": elapsed,
            }),
        )
        .await;
        true
    }

    async fn on_buzz_verdict(&mut self, correct: bool) -> bool {
        if !matches!(self.buzz, BuzzState::Locked { .. }) {
            return false;
        }
        if correct {
            self.validate_buzz().await;
        } else {
            self.reject_buzz().await;
        }
        true
    }

    async fn reject_buzz(&mut self) {
        let (user_id, remaining) = match (&self.buzz, &self.phase) {
            (
                BuzzState::Locked { user_id, .. },
                Phase::BuzzLocked { remaining, .. },
            ) => (*user_id, *remaining),
            _ => return,
        };
        self.buzz_excluded.insert(user_id);
        self.buzz = BuzzState::Open;
        self.phase = Phase::Playing {
            ends_at: Instant::now() + remaining,
        };
        self.arm_timer();
        self.broadcast(
            "BuzzRejected",
            json!({"room_id": self.room.id, "user_id": user_id}),
        )
        .await;
    }

    async fn validate_buzz(&mut self) {
        let (user_id, elapsed) = match &self.buzz {
            BuzzState::Locked { user_id, elapsed } => (*user_id, *elapsed),
            _ => return,
        };
        let Some(track) = self.current_track.clone() else {
            return;
        };
        let Some(round_id) = self.round.as_ref().map(|r| r.id) else {
            return;
        };
        // Score exactly like typed input at the buzz moment would have:
        // per-answer base value, order bonus for the first three finders,
        // speed bonus in the first 18% of the track window.
        let speed_bonus = elapsed < self.effective_track_duration() as f64 * 0.18;
        let multiplier = self.score_multiplier();
        let already = self
            .scores
            .found_answer_ids(round_id, user_id, track.id)
            .await;
        let mut total = 0.0f64;
        for answer in &track.answers {
            if already.contains(&answer.id) {
                continue;
            }
            let order = self
                .scores
                .players_who_found(round_id, answer.id, Some(user_id))
                .await
                + 1;
            let mut score = answer.score;
            if score > 0.0 {
                if order < 4 {
                    score += 0.5;
                }
                if speed_bonus {
                    score += 0.5;
                }
            }
            if multiplier != 1.0 && score > 0.0 {
                score *= multiplier;
            }
            let record = TrackRecord {
                track_id: track.id,
                answer_id: Some(answer.id),
                response_time: Some(elapsed),
                position: None,
                score: Some(score),
            };
            if self.scores.record_answer(round_id, user_id, &record).await {
                self.scores.add_score(round_id, user_id, score).await;
                total += score;
            }
        }
        let total_score = self.scores.user_score(round_id, user_id).await;
        let (name, photo) = self
            .store
            .players_info(&[user_id])
            .await
            .ok()
            .and_then(|m| m.get(&user_id).map(|p| (p.name.clone(), p.photo.clone())))
            .unwrap_or_else(|| (String::new(), None));
        let photo_url = events::resolve_photo_url(&self.photo_prefix, photo.as_deref(), &name);
        self.broadcast(
            "BuzzValidated",
            json!({
                "room_id": self.room.id,
                "user_id": user_id,
                "name": name,
                "photo_url": photo_url,
                "score": total,
                "total_score": total_score,
                "elapsed": elapsed,
            }),
        )
        .await;
        self.buzz = BuzzState::Idle;
        // The winner takes the track: end it early, the reveal shows
        // everyone what the answer was.
        self.on_track_end().await;
    }

    // ---- scoring ----------------------------------------------------------

    async fn check_answer(
        &mut self,
        user_id: i64,
        track_id: i64,
        text: String,
        client_words: Vec<String>,
        current_time: f64,
    ) -> CheckOutcome {
        let Some(round) = self.round.as_ref() else {
            return CheckOutcome::Bad;
        };
        if round.finished_at.is_some() || !self.is_current_track(track_id) {
            return CheckOutcome::Bad; // PHP: 409 round_ended/track_mismatch
        }
        if self.room.buzzer_mode {
            // Buzzer rooms are oral-answer only: the host validates, typed
            // input would bypass the buzz race entirely.
            return CheckOutcome::Bad;
        }

        let answers = self
            .current_track
            .as_ref()
            .map(|t| t.answers.clone())
            .unwrap_or_default();
        let hint = self.current_track.as_ref().and_then(|t| t.hint.clone());
        let total_answers = answers.len();
        let round_id = round.id;
        let room_id = self.room.id;
        let track_duration = self.effective_track_duration();
        let score_multiplier = self.score_multiplier();

        let req = CheckRequest {
            user_id,
            track_id,
            text,
            client_words,
            current_time,
            track_duration,
            hint,
            answers,
            total_track_answers: total_answers,
            score_multiplier,
        };

        let backend = RedisBackend {
            round_id,
            store: self.scores.clone(),
            handle: tokio::runtime::Handle::current(),
        };
        let outcome = tokio::task::spawn_blocking(move || {
            let mut backend = backend;
            scoring::check(&req, &mut backend)
        })
        .await
        .unwrap_or(CheckOutcome::Bad);

        if let CheckOutcome::Good {
            answers,
            total_score,
            found_all,
        } = &outcome
        {
            self.broadcast(
                "NewScore",
                events::new_score(
                    room_id,
                    user_id,
                    track_id,
                    answers,
                    *total_score,
                    current_time,
                ),
            )
            .await;
            if *found_all {
                let (name, photo) = self
                    .store
                    .players_info(&[user_id])
                    .await
                    .ok()
                    .and_then(|m| m.get(&user_id).map(|p| (p.name.clone(), p.photo.clone())))
                    .unwrap_or_else(|| (String::new(), None));
                let room_v = self.room_payload().await;
                let photo_url =
                    events::resolve_photo_url(&self.photo_prefix, photo.as_deref(), &name);
                self.broadcast(
                    "UserHasFoundAllTheAnswers",
                    events::user_found_all(&room_v, &name, user_id, &photo_url, current_time),
                )
                .await;
            }
        }
        outcome
    }

    fn is_current_track(&self, track_id: i64) -> bool {
        self.round
            .as_ref()
            .and_then(|r| r.tracks.get((r.current - 1).max(0) as usize))
            .map(|&id| id == track_id)
            .unwrap_or(false)
    }

    async fn track_listened(&mut self, user_id: i64, track_id: i64) {
        let Some(round) = self.round.as_ref() else {
            return;
        };
        if round.finished_at.is_some() || !round.tracks.contains(&track_id) {
            return;
        }
        let _ = self
            .scores
            .record_listened(
                round.id,
                user_id,
                &TrackRecord {
                    track_id,
                    answer_id: None,
                    response_time: None,
                    position: None,
                    score: None,
                },
            )
            .await;
    }

    // ---- broadcasts ---------------------------------------------------------

    async fn broadcast(&self, event: &str, data: Value) {
        self.hub
            .broadcast(&events::room_channel(self.room.id), event, data, None)
            .await;
    }

    async fn broadcast_public(&self, event: &str, data: Value) {
        self.hub
            .broadcast(&events::public_channel(self.room.id), event, data, None)
            .await;
    }

    async fn broadcast_public_state(&self) {
        let count = self
            .presence
            .member_count(self.room.id, Utc::now().timestamp())
            .await;
        let current = self.round.as_ref().map(|r| r.current).unwrap_or(0);
        let is_playing = self.round.as_ref().map(|r| r.is_playing).unwrap_or(false);
        self.hub
            .broadcast(
                &events::public_channel(self.room.id),
                "RoomPublicState",
                events::room_public_state(&self.room, count, current, is_playing),
                None,
            )
            .await;
    }

    async fn room_payload(&self) -> Value {
        json!({
            "id": self.room.id,
            "track_duration": self.effective_track_duration(),
            "base_track_duration": self.room.track_duration,
            "round_modifier": self.round.as_ref().and_then(|r| r.modifier.clone()),
            "pause_between_tracks": self.room.pause_between_tracks,
            "pause_between_rounds": self.room.pause_between_rounds,
            "tracks_by_round": self.room.tracks_by_round,
            "is_public": self.room.is_public,
            "is_playing": self.round.as_ref().map(|r| r.is_playing).unwrap_or(false),
        })
    }
}

struct RedisBackend {
    round_id: i64,
    store: Arc<dyn ScoreStore>,
    handle: tokio::runtime::Handle,
}

impl RedisBackend {
    fn run<F, T>(&self, fut: F) -> T
    where
        F: std::future::Future<Output = T>,
    {
        self.handle.block_on(fut)
    }
}

impl scoring::ScoreBackend for RedisBackend {
    fn found_answer_ids(&mut self, user_id: i64, track_id: i64) -> std::collections::HashSet<i64> {
        let store = self.store.clone();
        let round_id = self.round_id;
        self.run(async move { store.found_answer_ids(round_id, user_id, track_id).await })
            .into_iter()
            .collect()
    }

    fn record_track_details(
        &mut self,
        user_id: i64,
        track_id: i64,
        response_time: Option<f64>,
        score: Option<f64>,
        answer_id: Option<i64>,
    ) -> bool {
        let record = TrackRecord {
            track_id,
            answer_id,
            response_time,
            position: None,
            score,
        };
        let store = self.store.clone();
        let round_id = self.round_id;
        match answer_id {
            Some(_) => {
                self.run(async move { store.record_answer(round_id, user_id, &record).await })
            }
            None => {
                self.run(async move { store.record_listened(round_id, user_id, &record).await });
                true
            }
        }
    }

    fn players_who_found(&mut self, _track_id: i64, answer_id: i64, exclude_user: i64) -> usize {
        let store = self.store.clone();
        let round_id = self.round_id;
        self.run(async move {
            store
                .players_who_found(round_id, answer_id, Some(exclude_user))
                .await
        }) as usize
    }

    fn add_score(&mut self, user_id: i64, score: f64) {
        let store = self.store.clone();
        let round_id = self.round_id;
        self.run(async move { store.add_score(round_id, user_id, score).await })
    }

    fn get_user_score(&mut self, user_id: i64) -> f64 {
        let store = self.store.clone();
        let round_id = self.round_id;
        self.run(async move { store.user_score(round_id, user_id).await })
    }

    fn count_found_for_user(&mut self, user_id: i64, track_id: i64) -> usize {
        let store = self.store.clone();
        let round_id = self.round_id;
        self.run(async move {
            store
                .count_found_for_user(round_id, user_id, track_id)
                .await
        })
    }
}
