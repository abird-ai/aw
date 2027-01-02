//! A single borrowed request. Configuration does no work until polled.
use super::*;
use std::future::{pending, IntoFuture, Pending};

pub(crate) type Events = fn(&AgentEvent) -> Result<()>;

pub(crate) fn callbacks(
    mut observe: impl FnMut(&AgentEvent) -> Result<()> + Send,
    mut deliver: Option<impl FnMut(&AgentEvent) -> Result<()> + Send>,
) -> (impl FnMut(&AgentEvent) -> Result<()> + Send, bool) {
    let previews = deliver.is_some();
    let callback = move |value: &AgentEvent| {
        if !matches!(value, AgentEvent::Delta { .. }) {
            observe(value)?;
        }
        deliver.as_mut().map_or(Ok(()), |sink| sink(value))
    };
    (callback, previews)
}

pub(crate) fn previews(
    mut sink: impl FnMut(&str) -> Result<()> + Send,
) -> impl FnMut(&AgentEvent) -> Result<()> + Send {
    move |value| match value {
        AgentEvent::Delta { text, .. } => sink(text),
        _ => Ok(()),
    }
}

struct Request<'a> {
    agent: &'a mut Agent,
    source: Option<input_history::Source>,
    request: Generate<'a>,
}

#[must_use = "a submission must be awaited or driven"]
pub struct Submission<'a, C = Pending<()>, E = Events, D = Events> {
    body: Request<'a>,
    cancel: C,
    event: E,
    delivery: Option<D>,
}

impl Agent {
    /// Submit one text prompt using the currently authorized default selection.
    pub fn prompt<'a>(&'a mut self, text: impl Into<Cow<'a, str>>) -> Submission<'a> {
        self.generate(Generate::text(text))
    }

    /// Submit ordered input. Without an output sink, no preview is requested.
    pub fn generate<'a>(&'a mut self, request: Generate<'a>) -> Submission<'a> {
        Submission {
            body: Request {
                agent: self,
                source: None,
                request,
            },
            cancel: pending(),
            event: |_| Ok(()),
            delivery: None,
        }
    }

    /// A trusted host supplies provenance and must explicitly select the payer.
    pub fn generate_from<'a>(
        &'a mut self,
        source: input_history::Source,
        request: Generate<'a>,
    ) -> Submission<'a> {
        let mut submission = self.generate(request);
        submission.body.source = Some(source);
        submission
    }
}

impl<'a, C, E, D> Submission<'a, C, E, D> {
    pub fn cancel_on(
        self,
        signal: &'a CancellationToken,
    ) -> Submission<'a, impl Future<Output = ()> + Send + 'a, E, D> {
        self.cancel_when(signal.cancelled())
    }

    pub fn cancel_when<F: Future<Output = ()> + Send>(self, cancel: F) -> Submission<'a, F, E, D> {
        Submission {
            body: self.body,
            cancel,
            event: self.event,
            delivery: self.delivery,
        }
    }

    /// Fallible lifecycle observer. Runs before output delivery, never on deltas.
    pub fn on_event<F: FnMut(&AgentEvent) -> Result<()> + Send>(
        self,
        event: F,
    ) -> Submission<'a, C, F, D> {
        Submission {
            body: self.body,
            cancel: self.cancel,
            event,
            delivery: self.delivery,
        }
    }

    /// Select a provisional text sink. Replaces any prior output sink.
    pub fn on_preview<F: FnMut(&str) -> Result<()> + Send>(
        self,
        preview: F,
    ) -> Submission<'a, C, E, impl FnMut(&AgentEvent) -> Result<()> + Send> {
        self.on_output(previews(preview))
    }

    /// Select a single sink for both lifecycle facts and text deltas.
    pub fn on_output<F: FnMut(&AgentEvent) -> Result<()> + Send>(
        self,
        output: F,
    ) -> Submission<'a, C, E, F> {
        Submission {
            body: self.body,
            cancel: self.cancel,
            event: self.event,
            delivery: Some(output),
        }
    }

    #[cfg(feature = "structured-output")]
    pub fn schema(mut self, schema: &OutputSchema) -> Self {
        self.body.request = self.body.request.schema(schema);
        self
    }
}

impl<'a, C, E, D> IntoFuture for Submission<'a, C, E, D>
where
    C: Future<Output = ()> + Send + 'a,
    E: FnMut(&AgentEvent) -> Result<()> + Send + 'a,
    D: FnMut(&AgentEvent) -> Result<()> + Send + 'a,
{
    type Output = Result<crate::Turn>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;
    fn into_future(self) -> Self::IntoFuture {
        // One pin for the large driver, no task or separate event pump.
        Box::pin(async move {
            let Self {
                body:
                    Request {
                        agent,
                        source,
                        request,
                    },
                cancel,
                event,
                delivery,
            } = self;
            let default;
            let selected = match request.selected {
                Some(selected) => selected,
                None if source.is_some() => {
                    return Err(Error::Denied(
                        "trusted submission requires an explicit provider selection",
                    ))
                }
                None => {
                    default = agent.default_selection()?;
                    &default
                }
            };
            let (prompt, options) = request.prepare()?;
            agent
                .generate_inner(
                    selected,
                    (prompt, source.unwrap_or_default(), None),
                    cancel,
                    callbacks(event, delivery),
                    None,
                    &options,
                )
                .await
        })
    }
}
