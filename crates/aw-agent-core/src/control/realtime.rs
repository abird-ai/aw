//! Finite, in-memory conversations over application-supplied, encoded tracks.
//! No device activation, provider fallback or implicit recording.
use super::*;
use crate::{
    ContentType, InvocationIdentity, OutputSpec, Part, PromptMedia, PromptPart, ProviderSelection,
    TurnOptions,
};
use std::{num::NonZeroU32, sync::Weak, time::Duration};

mod guide;
pub use guide::{Guide, Mark, Overlay};

// The drive, never a retained provider request or viewer, owns disclosure.
#[derive(Default)]
pub(super) struct Lease {
    guide: Option<Box<guide::RoutePin>>,
}

/// One binding generation, not an OS device number or an access grant.
pub type TrackId = NonZeroU64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Microphone,
    Camera,
    Window {
        width: NonZeroU32,
        height: NonZeroU32,
    },
    Still,
    /// Coordinates in the original, cropped window's pixel space.
    Pointer {
        window: TrackId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Track {
    pub id: TrackId,
    pub source: Source,
    /// Hard reservation for this encoded segment, zero for a pointer.
    pub bytes: usize,
}

/// Authenticated host check, local only. Authorize the complete route,
/// including endpoint generation, capture, disclosure and answer audience.
pub struct Route<'a> {
    pub identity: &'a InvocationIdentity,
    pub site: &'a str,
    pub tracks: &'a [Track],
    pub output: OutputSpec,
}

type Authorize = dyn Fn(Route<'_>) -> Result<()> + Send + Sync;

#[derive(Clone)]
struct Binding {
    tracks: Arc<[Track]>,
    output: OutputSpec,
    selected: ProviderSelection,
    site: Arc<str>,
    controller: AgentSessionController,
    authorize: Arc<Authorize>,
    end: CancellationToken,
}

impl Binding {
    fn preflight(&self) -> Result<()> {
        if !(1..=8).contains(&self.tracks.len()) {
            return Err(Error::Limit("live track count"));
        }
        let mut remaining = TurnOptions::MAX_MEDIA_BYTES;
        for (index, track) in self.tracks.iter().enumerate() {
            let valid = match track.source {
                Source::Pointer { window } => {
                    track.bytes == 0
                        && self
                            .tracks
                            .iter()
                            .any(|t| t.id == window && matches!(t.source, Source::Window { .. }))
                }
                Source::Window { width, height } => {
                    track.bytes > 0
                        && u64::from(width.get()) * u64::from(height.get()) <= 32_000_000
                }
                _ => track.bytes > 0,
            };
            if !valid || self.tracks[..index].iter().any(|t| t.id == track.id) {
                return Err(Error::Denied("invalid or duplicate live track"));
            }
            remaining = remaining
                .checked_sub(track.bytes)
                .ok_or(Error::Limit("live media reservations"))?;
        }
        self.check()?;
        self.selected.provider().preflight_capture(
            &self.selected.identity().model,
            &self.tracks,
            self.output,
        )?;
        self.check()
    }

    fn check(&self) -> Result<()> {
        if self.end.is_cancelled() {
            return Err(Error::Cancelled);
        }
        self.selected.revalidate()?;
        let c = &self.controller;
        c.with_runtime(|r| {
            let env = c.active_envelope(r)?;
            if self.tracks.iter().any(|t| t.source == Source::Microphone) && !env.spec().microphone
            {
                return Err(Error::Denied("microphone outside Actor Envelope"));
            }
            if env.site() != &*self.site {
                return Err(Error::Denied("live execution site changed"));
            }
            Ok(())
        })?;
        (self.authorize)(Route {
            identity: self.selected.identity(),
            site: &self.site,
            tracks: &self.tracks,
            output: self.output,
        })?;
        c.verify_current_binding()?;
        self.selected.revalidate()?;
        if self.end.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }
}

/// Times are on one monotonic clock relative to the start of this take.
/// The application maps its device clocks before supplying encoded media.
#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    pub start: Duration,
    pub duration: Duration,
    pub uncertainty: Duration,
}

#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub track: TrackId,
    pub stamp: Stamp,
    /// Index in the *original* ordered prompt, not in a sorted frame list.
    pub part: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub pointer: TrackId,
    /// Exact presentation time of the referenced frame in this take.
    pub at: Duration,
    pub x: u32,
    pub y: u32,
}

/// Non-replayable mapping available only to a finite provider that opted in.
/// Neither bytes nor coordinates appear in preflight, history or diagnostics.
pub struct Timeline {
    // A provider may retain its options. Don't keep either the provider
    // registration or the Session alive through that reference.
    binding: Weak<Binding>,
    tracks: Arc<[Track]>,
    segments: Vec<Segment>,
    windows: Vec<(TrackId, Vec<Duration>)>,
    points: Vec<Point>,
    end: Duration,
    key: NonZeroU64,
    lease: Weak<Lease>,
}

impl Timeline {
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }
    pub fn points(&self) -> &[Point] {
        &self.points
    }
    /// Normalized presentation order for an explicitly indexed window.
    /// A bare encoded clip supplies no independent frame evidence.
    pub fn frames(&self, window: TrackId) -> Option<&[Duration]> {
        self.windows
            .iter()
            .find(|(id, _)| *id == window)
            .map(|(_, frames)| frames.as_slice())
    }
    pub fn duration(&self) -> Duration {
        self.end
    }
    pub fn key(&self) -> NonZeroU64 {
        self.key
    }

    pub(crate) fn check(&self, selected: &ProviderSelection) -> Result<()> {
        let binding = self
            .binding
            .upgrade()
            .filter(|b| b.selected.same_selection(selected))
            .ok_or(Error::Denied("live binding changed"))?;
        binding.check()?;
        let lease = self
            .lease
            .upgrade()
            .ok_or(Error::Denied("expired live disclosure"))?;
        if let Some(route) = &lease.guide {
            route.check(&binding)?;
        }
        Ok(())
    }
}

pub struct Builder<'a> {
    agent: &'a mut Agent,
    controller: &'a AgentSessionController,
    selected: &'a ProviderSelection,
    verify: &'a ClaimedInputVerification<'a>,
    tracks: Vec<Track>,
    output: OutputSpec,
    max_duration: Duration,
    tolerance: Duration,
}

impl<'a> Builder<'a> {
    pub(super) fn new(
        agent: &'a mut Agent,
        controller: &'a AgentSessionController,
        selected: &'a ProviderSelection,
        verify: &'a ClaimedInputVerification<'a>,
    ) -> Self {
        Self {
            agent,
            controller,
            selected,
            verify,
            tracks: vec![],
            output: OutputSpec::default(),
            max_duration: Duration::from_secs(30),
            tolerance: Duration::from_millis(20),
        }
    }
    pub fn input(mut self, track: Track) -> Self {
        // Remember overflow without permitting unbounded builder growth.
        if self.tracks.len() <= 8 {
            self.tracks.push(track);
        }
        self
    }
    pub fn response(mut self, output: OutputSpec) -> Self {
        self.output = output;
        self
    }
    pub fn timing(mut self, max_duration: Duration, tolerance: Duration) -> Self {
        self.max_duration = max_duration;
        self.tolerance = tolerance;
        self
    }

    /// Validate the whole combination before the caller arms its sources.
    /// The returned Turn, not an implicit speaker or file, owns the result.
    pub fn open(
        self,
        authorize: impl Fn(Route<'_>) -> Result<()> + Send + Sync + 'static,
    ) -> Result<Conversation<'a>> {
        self.controller.check_agent_binding(self.agent)?;
        self.agent.check_immediate(self.selected)?;
        self.output.validate()?;
        if self.max_duration.is_zero()
            || self.max_duration > Duration::from_secs(120)
            || self.tolerance > self.max_duration
            || self.tolerance > Duration::from_millis(100)
            || !(1..=8).contains(&self.tracks.len())
        {
            return Err(Error::Limit("live capture bounds"));
        }
        let binding = Arc::new(Binding {
            tracks: self.tracks.into(),
            output: self.output,
            selected: self.selected.clone(),
            site: self.agent.tool_execution_site().into(),
            controller: self.controller.clone(),
            authorize: Arc::new(authorize),
            end: CancellationToken::new(),
        });
        binding.preflight()?;
        let highest_track = binding.tracks.iter().map(|t| t.id).max().unwrap();
        Ok(Conversation {
            agent: self.agent,
            verify: self.verify,
            binding,
            max_duration: self.max_duration,
            tolerance: self.tolerance,
            last_key: 0,
            highest_track,
            playback: None,
        })
    }
}

/// One borrow, zero or more independently claimed ordinary Turns.
pub struct Conversation<'a> {
    agent: &'a mut Agent,
    verify: &'a ClaimedInputVerification<'a>,
    binding: Arc<Binding>,
    max_duration: Duration,
    tolerance: Duration,
    last_key: u64,
    highest_track: TrackId,
    playback: Option<CancellationToken>,
}
impl Drop for Conversation<'_> {
    fn drop(&mut self) {
        self.binding.end.cancel();
        self.stop_playback();
    }
}

impl<'a> Conversation<'a> {
    /// Cancel on device loss or withdrawal. A new binding requires fresh consent.
    pub fn cancellation(&self) -> CancellationToken {
        self.binding.end.clone()
    }

    /// Change the whole set between takes. Kept tracks must be identical;
    /// new bindings use fresh increasing IDs. Failure leaves the old set intact.
    /// For immediate withdrawal cancel the live binding, without preflight.
    pub fn select_inputs(&mut self, tracks: &[Track]) -> Result<()> {
        if tracks.len() > 8 {
            return Err(Error::Limit("live track count"));
        }
        let mut highest = self.highest_track;
        for track in tracks {
            if track.id <= self.highest_track && !self.binding.tracks.contains(track) {
                return Err(Error::Conflict("retired or changed live track"));
            }
            highest = highest.max(track.id);
        }
        self.agent.check_immediate(&self.binding.selected)?;
        let next = Binding {
            tracks: tracks.into(),
            ..(*self.binding).clone()
        };
        next.preflight()?;
        self.stop_playback();
        self.binding = Arc::new(next);
        self.highest_track = highest;
        Ok(())
    }

    /// Withdraw all endpoints for this response, not a Tool or its settlement.
    pub fn stop_playback(&mut self) {
        if let Some(stop) = self.playback.take() {
            stop.cancel();
        }
    }

    /// Release one accepted part to an explicitly authorized endpoint. The
    /// endpoint must flush on interruption, even when no more data arrives.
    pub fn present<'t, A>(
        &self,
        turn: &'t Turn,
        part: usize,
        endpoint: TrackId,
        authorize: A,
    ) -> Result<(Part<'t>, Presentation<A>)>
    where
        A: Fn(&InvocationIdentity, TrackId, ContentType) -> Result<()>,
    {
        let (value, presentation) = self.endpoint(turn, part, endpoint, authorize)?;
        presentation.check()?;
        Ok((value, presentation))
    }

    /// Release final text to an application-selected synthesizer and speaker.
    /// The callback must authorize this combined route for both the text and
    /// resulting audio. No automatic synthesis, network request or playback.
    pub fn speech<'t, A>(
        &self,
        turn: &'t Turn,
        part: usize,
        endpoint: TrackId,
        authorize: A,
    ) -> Result<(&'t str, Presentation<A>)>
    where
        A: Fn(&InvocationIdentity, TrackId, ContentType) -> Result<()>,
    {
        let (value, mut presentation) = self.endpoint(turn, part, endpoint, authorize)?;
        let Part::Text(text) = value else {
            return Err(Error::Denied("speech requires released text"));
        };
        presentation.speech = true;
        presentation.check()?;
        Ok((text, presentation))
    }

    fn endpoint<'t, A>(
        &self,
        turn: &'t Turn,
        part: usize,
        endpoint: TrackId,
        authorize: A,
    ) -> Result<(Part<'t>, Presentation<A>)> {
        let stop = self
            .playback
            .as_ref()
            .filter(|token| {
                turn.playback
                    .as_ref()
                    .is_some_and(|pin| pin.same_signal(token))
            })
            .ok_or(Error::Conflict("not the current live answer"))?;
        let value = turn
            .answer()
            .and_then(|a| a.parts().nth(part))
            .ok_or(Error::Conflict("missing released part"))?;
        let binding = &self.binding;
        binding.check()?;
        let presentation = Presentation {
            binding: Arc::downgrade(binding),
            endpoint,
            kind: value.kind(),
            speech: false,
            authorize,
            stop: stop.clone(),
            end: binding.end.clone(),
            queued: 0,
            presented: 0,
        };
        Ok((value, presentation))
    }

    /// Use the authenticated Actor's normal, monotonic self-Message sequence.
    /// A dropped take consumes its key locally but never submits work.
    pub fn begin_input(&mut self, key: NonZeroU64) -> Result<Take<'_, 'a>> {
        self.binding.check()?;
        if key.get() <= self.last_key {
            return Err(Error::Conflict("stale live key"));
        }
        self.stop_playback();
        self.last_key = key.get();
        Ok(Take {
            call: self,
            key,
            lease: Arc::default(),
            clips: vec![],
            windows: vec![],
            decoded_pixels: 0,
            points: vec![],
            suffix: vec![],
            failed: false,
        })
    }
}

/// One sink and part. Positions count the sink's samples or displayed frames,
/// never received bytes or elapsed wall time. Stop does not undo past progress.
pub struct Presentation<A> {
    binding: Weak<Binding>,
    endpoint: TrackId,
    kind: ContentType,
    speech: bool,
    authorize: A,
    stop: CancellationToken,
    end: CancellationToken,
    queued: u64,
    presented: u64,
}

impl<A: Fn(&InvocationIdentity, TrackId, ContentType) -> Result<()>> Presentation<A> {
    /// Observe withdrawal without gaining control of another sink.
    pub async fn interrupted(&self) {
        tokio::select! {
            _ = self.stop.cancelled() => (),
            _ = self.end.cancelled() => (),
        }
    }
    pub fn check(&self) -> Result<()> {
        if self.stop.is_cancelled() || self.end.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let binding = self.binding.upgrade().ok_or(Error::Cancelled)?;
        let identity = binding.selected.identity();
        (self.authorize)(identity, self.endpoint, self.kind)?;
        if self.speech {
            (self.authorize)(identity, self.endpoint, ContentType::Audio)?;
        }
        binding.check()?;
        if self.speech || self.kind == ContentType::Audio {
            let c = &binding.controller;
            c.with_runtime(|r| {
                if !c.active_envelope(r)?.spec().speaker {
                    return Err(Error::Denied("speaker outside Actor Envelope"));
                }
                Ok(())
            })?;
        }
        if self.stop.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }
    pub fn queued_through(&mut self, position: u64) -> Result<()> {
        self.check()?;
        if position < self.queued {
            return Err(Error::Conflict("stale queued position"));
        }
        self.queued = position;
        Ok(())
    }
    pub fn presented_through(&mut self, position: u64) -> Result<()> {
        self.check()?;
        if !(self.presented..=self.queued).contains(&position) {
            return Err(Error::Conflict("unconfirmed presentation position"));
        }
        self.presented = position;
        Ok(())
    }
    pub fn position(&self) -> u64 {
        self.presented
    }
}

/// One complete, independently decodable segment per selected media track.
/// Track order is declared at open; authored reference parts follow the segment.
pub struct Take<'call, 'session> {
    call: &'call mut Conversation<'session>,
    key: NonZeroU64,
    lease: Arc<Lease>,
    clips: Vec<(TrackId, Stamp, PromptMedia)>,
    windows: Vec<(TrackId, Vec<Duration>)>,
    decoded_pixels: u64,
    points: Vec<Point>,
    suffix: Vec<PromptPart>,
    failed: bool,
}

impl<'call> Take<'call, '_> {
    fn track(&self, id: TrackId) -> Result<Track> {
        self.call
            .binding
            .tracks
            .iter()
            .find(|t| t.id == id)
            .copied()
            .ok_or(Error::Denied("track not selected"))
    }

    // Poison until the entire edit succeeds. Never let a caller ignore
    // an error and submit a partial demonstration.
    fn start_edit(&mut self) -> Result<()> {
        if self.failed {
            return Err(Error::Conflict("incomplete capture"));
        }
        self.failed = true;
        if self.call.binding.end.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    /// Normalized media only, never a blocking capture or a decoder callback.
    /// A rejected segment invalidates the take rather than dropping content.
    pub fn push(&mut self, track: TrackId, stamp: Stamp, media: PromptMedia) -> Result<()> {
        self.start_edit()?;
        self.call.binding.check()?;
        let source = self.track(track)?;
        let kind = match source.source {
            Source::Microphone => ContentType::Audio,
            Source::Camera | Source::Window { .. } => ContentType::Video,
            Source::Still => ContentType::Image,
            Source::Pointer { .. } => return Err(Error::Denied("use a timed point")),
        };
        if stamp.uncertainty > self.call.tolerance
            || stamp.duration.is_zero()
            || stamp
                .start
                .checked_add(stamp.duration)
                .is_none_or(|end| end > self.call.max_duration)
            || self.clips.iter().any(|c| c.0 == track)
            || Part::media(&media).kind() != kind
            || media.bytes().len() > source.bytes
        {
            return Err(Error::Denied("invalid live segment"));
        }
        self.clips.push((track, stamp, media));
        self.failed = false;
        Ok(())
    }

    /// Supply the complete, trusted decoder's presentation index for a
    /// fixed-geometry window. Identity is (take, binding, frame ordinal).
    pub fn push_window(
        &mut self,
        track: TrackId,
        stamp: Stamp,
        media: PromptMedia,
        frames: Vec<Duration>,
    ) -> Result<()> {
        self.push(track, stamp, media)?;
        self.failed = true;
        let Source::Window { width, height } = self.track(track)?.source else {
            return Err(Error::Denied("not a window"));
        };
        if !(1..=7200).contains(&frames.len())
            || frames[0] != stamp.start
            || frames.windows(2).any(|pair| pair[0] >= pair[1])
            || frames[frames.len() - 1] >= stamp.start + stamp.duration
        {
            return Err(Error::Conflict("invalid window frame index"));
        }
        self.decoded_pixels +=
            u64::from(width.get()) * u64::from(height.get()) * frames.len() as u64;
        if self.decoded_pixels > 1_920 * 1_080 * 30 * 120 {
            return Err(Error::Limit("decoded window pixels"));
        }
        self.windows.push((track, frames));
        self.failed = false;
        Ok(())
    }

    pub fn point(&mut self, point: Point) -> Result<()> {
        self.start_edit()?;
        let Source::Pointer { window } = self.track(point.pointer)?.source else {
            return Err(Error::Denied("not a pointer track"));
        };
        let Source::Window { width, height } = self.track(window)?.source else {
            return Err(Error::Denied("not a window"));
        };
        if point.x >= width.get()
            || point.y >= height.get()
            || self.points.len() >= 256
            || self
                .points
                .iter()
                .rev()
                .find(|p| p.pointer == point.pointer)
                .is_some_and(|p| p.at >= point.at)
        {
            return Err(Error::Denied("invalid live point"));
        }
        self.points.push(point);
        self.failed = false;
        Ok(())
    }

    pub fn text(&mut self, text: impl Into<String>) -> Result<()> {
        self.append(PromptPart::Text(text.into()))
    }
    pub fn attach(&mut self, media: PromptMedia) -> Result<()> {
        self.append(PromptPart::Media(media))
    }
    fn append(&mut self, part: PromptPart) -> Result<()> {
        self.start_edit()?;
        self.suffix.push(part);
        TurnOptions::validate_ordered_parts(&self.suffix, "")?;
        self.failed = false;
        Ok(())
    }

    /// Seal a half-open interval, then immediately claim it or decline.
    /// This never enqueues a projection for a different Turn to pick up.
    pub async fn submit(self, end: Duration) -> Result<Turn> {
        self.seal(end)?
            .run_next()
            .await?
            .ok_or(Error::Conflict("live Input lost its claim"))
    }

    /// Finish the cut without dispatch. Configure the ordinary borrowed
    /// Turn callbacks, then run it while this conversation remains pinned.
    pub fn seal(mut self, end: Duration) -> Result<TurnDrive<'call, session::Managed<'call>>> {
        self.start_edit()?;
        let binding = &self.call.binding;
        if end.is_zero() || end > self.call.max_duration {
            return Err(Error::Limit("live duration"));
        }
        let mut parts = Vec::new();
        let mut segments = Vec::new();
        for track in binding.tracks.iter() {
            if let Source::Pointer { window } = track.source {
                let mut found = false;
                for point in self.points.iter().filter(|p| p.pointer == track.id) {
                    found = true;
                    if let Some((_, frames)) = self.windows.iter().find(|(id, _)| *id == window) {
                        if frames.binary_search(&point.at).is_err() {
                            return Err(Error::Conflict("point does not identify a window frame"));
                        }
                    }
                    if !self.clips.iter().any(|(id, stamp, _)| {
                        *id == window
                            && point.at >= stamp.start
                            && point.at < stamp.start + stamp.duration
                    }) {
                        return Err(Error::Conflict("point outside selected window segment"));
                    }
                }
                if !found {
                    return Err(Error::Conflict("missing pointer track"));
                }
                continue;
            }
            let (_, stamp, clip) = self
                .clips
                .iter()
                .find(|c| c.0 == track.id)
                .ok_or(Error::Conflict("missing live track"))?;
            if stamp.start + stamp.duration > end {
                return Err(Error::Conflict("track extends beyond cut"));
            }
            segments.push(Segment {
                track: track.id,
                stamp: *stamp,
                part: parts.len(),
            });
            parts.push(PromptPart::Media(clip.clone()));
        }
        parts.append(&mut self.suffix);
        let mut options = TurnOptions {
            output: binding.output,
            ..Default::default()
        };
        let prompt = crate::Input::from_parts(crate::Intent::Followup { after: None }, parts)?
            .bind_immediate(&mut options)?;
        let lease = self.lease;
        let timeline = Timeline {
            binding: Arc::downgrade(binding),
            tracks: binding.tracks.clone(),
            segments,
            windows: self.windows,
            points: self.points,
            end,
            key: self.key,
            lease: Arc::downgrade(&lease),
        };
        let options = options.with_generation(timeline);
        binding.check()?;
        Ok(binding
            .controller
            .drive(self.call.agent, Some(&binding.selected), self.call.verify)
            .live(
                self.key,
                prompt,
                options,
                lease,
                &binding.end,
                &mut self.call.playback,
            ))
    }
}
