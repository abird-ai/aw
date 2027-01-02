//! Finite, in-memory conversations over application-supplied, encoded tracks.
//! No device activation, provider fallback, recording or presentation.
use super::*;
use crate::{
    runtime::{MessageKind, TurnTarget},
    ContentType, InvocationIdentity, OutputSpec, Part, PromptMedia, PromptPart, ProviderSelection,
    TurnOptions,
};
use std::{num::NonZeroU32, sync::Weak, time::Duration};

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

struct Binding {
    tracks: Arc<[Track]>,
    output: OutputSpec,
    selected: ProviderSelection,
    controller: AgentSessionController,
    authorize: Box<Authorize>,
    end: CancellationToken,
}

impl Binding {
    fn check(&self) -> Result<()> {
        if self.end.is_cancelled() {
            return Err(Error::Cancelled);
        }
        self.selected.revalidate()?;
        let c = &self.controller;
        let site = c.with_runtime(|r| {
            let env = c.active_envelope(r)?;
            if self.tracks.iter().any(|t| t.source == Source::Microphone) && !env.spec().microphone
            {
                return Err(Error::Denied("microphone outside Actor Envelope"));
            }
            Ok(env.site().to_owned())
        })?;
        (self.authorize)(Route {
            identity: self.selected.identity(),
            site: &site,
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
    points: Vec<Point>,
    end: Duration,
    key: NonZeroU64,
    lease: Weak<()>,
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
        self.lease
            .upgrade()
            .map(|_| ())
            .ok_or(Error::Denied("expired live disclosure"))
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
        self.agent.check_capture(self.selected)?;
        self.output.validate()?;
        if self.max_duration.is_zero()
            || self.max_duration > Duration::from_secs(120)
            || self.tolerance > self.max_duration
            || self.tolerance > Duration::from_millis(100)
            || !(1..=8).contains(&self.tracks.len())
        {
            return Err(Error::Limit("live capture bounds"));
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
        let binding = Arc::new(Binding {
            tracks: self.tracks.into(),
            output: self.output,
            selected: self.selected.clone(),
            controller: self.controller.clone(),
            authorize: Box::new(authorize),
            end: CancellationToken::new(),
        });
        binding.check()?;
        self.selected.provider().preflight_capture(
            &self.selected.identity().model,
            &binding.tracks,
            self.output,
        )?;
        binding.check()?;
        Ok(Conversation {
            agent: self.agent,
            verify: self.verify,
            binding,
            max_duration: self.max_duration,
            tolerance: self.tolerance,
            last_key: 0,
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
}
impl Drop for Conversation<'_> {
    fn drop(&mut self) {
        self.binding.end.cancel();
    }
}

impl<'a> Conversation<'a> {
    /// Cancel on device loss or withdrawal. A new binding requires fresh consent.
    pub fn cancellation(&self) -> CancellationToken {
        self.binding.end.clone()
    }

    /// Use the authenticated Actor's normal, monotonic self-Message sequence.
    /// A dropped take consumes its key locally but never submits work.
    pub fn begin_input(&mut self, key: NonZeroU64) -> Result<Take<'_, 'a>> {
        self.binding.check()?;
        if key.get() <= self.last_key {
            return Err(Error::Conflict("stale live key"));
        }
        self.last_key = key.get();
        Ok(Take {
            call: self,
            key,
            clips: vec![],
            points: vec![],
            suffix: vec![],
            failed: false,
        })
    }
}

/// One complete, independently decodable segment per selected media track.
/// Track order is declared at open; authored reference parts follow the segment.
pub struct Take<'call, 'session> {
    call: &'call mut Conversation<'session>,
    key: NonZeroU64,
    clips: Vec<(TrackId, Stamp, PromptMedia)>,
    points: Vec<Point>,
    suffix: Vec<PromptPart>,
    failed: bool,
}

impl Take<'_, '_> {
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
    pub async fn submit(mut self, end: Duration) -> Result<Turn> {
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
        TurnOptions::validate_ordered_parts(&parts, "")?;
        let prompt = TurnOptions::project_input_parts(&parts);
        let lease = Arc::new(());
        let timeline = Timeline {
            binding: Arc::downgrade(binding),
            tracks: binding.tracks.clone(),
            segments,
            points: self.points,
            end,
            key: self.key,
            lease: Arc::downgrade(&lease),
        };
        let options = TurnOptions {
            parts,
            output: binding.output,
            ..Default::default()
        }
        .with_generation(timeline);
        binding.check()?;
        let owner = &binding.controller;
        let message = ActorMessage {
            id: self.key.get(),
            source_sequence: self.key.get(),
            from: owner.actor,
            to: owner.actor,
            turn: TurnTarget::Exact(self.call.agent.next_turn_id()),
            priority: 0,
            kind: MessageKind::Input,
            payload: prompt,
            content_type: ContentType::Text,
        };
        owner
            .run_claim(
                self.call.agent,
                Some(&binding.selected),
                Some(&binding.end),
                self.call.verify,
                Claim::Immediate(message, &options),
                |_| Ok(()),
            )
            .await?
            .ok_or(Error::Conflict("live Input lost its claim"))
    }
}
