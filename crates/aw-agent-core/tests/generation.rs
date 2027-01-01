//! The real Agent loop, without network, storage or credentials.
use aw_agent_core::*;
use std::{future::pending, sync::Arc};

struct ProgressThen(&'static str);

impl Provider for ProgressThen {
    fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
        intent.text(true)
    }

    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        Box::pin(async move {
            if call.request().messages().last().unwrap().role == Role::Tool {
                out.text(self.0)?;
                return Ok(ModelReply::answer(Usage::default()));
            }
            out.text("checking")?;
            // The ordinary undeclared-tool denial supplies a factual result.
            ModelReply::calls(
                vec![ToolCall {
                    id: "read-1".into(),
                    name: "unavailable".into(),
                    arguments: serde_json::json!({}),
                }],
                Usage::default(),
            )
        })
    }
}

#[tokio::test]
async fn only_the_final_round_can_supply_an_answer() -> Result<()> {
    for last in ["", "finished"] {
        let mut agent =
            Agent::builder(Arc::new(ProgressThen(last)), AgentOptions::new("p", "m")).build()?;
        let result = agent
            .generate(Generate::text("go"), pending(), |event| {
                assert!(!matches!(event, AgentEvent::Delta { .. }));
            })
            .await?;
        assert_eq!(result.turn().invocations.len(), 2);
        // A no-effect denial does not emit the ordinary execution separator.
        assert_eq!(result.turn().answer, format!("checking{last}"));
        if last.is_empty() {
            assert_eq!(result.turn().outcome, Outcome::Incomplete);
            assert!(result.answer().is_none());
        } else {
            let mut parts = result.answer().unwrap().parts();
            assert!(matches!(parts.next(), Some(Part::Text("finished"))));
            assert!(parts.next().is_none());
        }
    }
    Ok(())
}

#[tokio::test]
async fn invalid_requests_never_enter_the_turn() -> Result<()> {
    use ContentType::{Binary, Image, Text};
    let mut agent =
        Agent::builder(Arc::new(ProgressThen("")), AgentOptions::new("p", "m")).build()?;
    assert!(OutputSpec::allow([Text]).require([Image]).is_err());
    for spec in [
        OutputSpec::allow([]),
        OutputSpec::allow([Binary]),
        OutputSpec::allow([Image]),
    ] {
        assert!(agent
            .generate(Generate::text("go").output(spec), pending(), |_| panic!())
            .await
            .is_err());
    }
    assert!(agent
        .generate_from(
            Default::default(),
            Generate::text("go"),
            pending(),
            |_| panic!(),
        )
        .await
        .is_err());
    assert!(agent.turns().is_empty());
    Ok(())
}

#[test]
fn capture_is_private_and_dispatch_is_monotonic() -> Result<()> {
    use response::*;
    let spec = ResponseSpec::new("m", OutputSpec::default())?.with_calls(["read"], ["old"])?;
    let mut stage = spec.stage();
    stage.writer().text("discard")?;
    assert!(matches!(
        stage.finish(Ok(ModelResponse::Rejected(RejectedProposal::new(
            2,
            CallFault::InvalidId
        )?)))?,
        ModelResponse::Rejected(_)
    ));
    let mut next = spec.stage();
    next.writer().note_possible_dispatch();
    assert!(matches!(
        next.settle(Err(Error::BeforeDispatch("correction refused"))),
        Err(Error::Protocol(_))
    ));
    let bad = ModelReply::calls(
        vec![ToolCall {
            id: "old".into(),
            name: "read".into(),
            arguments: serde_json::json!({}),
        }],
        Usage::default(),
    );
    assert!(spec.stage().settle(bad).is_err());
    Ok(())
}

#[test]
fn rejected_writes_are_sticky() {
    let mut delivered = 0;
    let mut sink = |_: &str| {
        delivered += 1;
        Err(Error::Cancelled)
    };
    let mut out = ModelOutput::new(&mut sink);
    assert!(out.text("first").is_err());
    assert!(out.text("second").is_err());
    assert!(out.check().is_err());
    assert!(matches!(
        out.settle(Err(Error::BeforeDispatch("not sent"))),
        Err(Error::Cancelled)
    ));
    assert_eq!(delivered, 1);

    let mut sink = |_: &str| Err(Error::BeforeDispatch("not sent"));
    let mut out = ModelOutput::new(&mut sink);
    assert!(out.text("delta").is_err());
    assert!(matches!(
        out.settle(Ok(ModelReply::answer(Usage::default()))),
        Err(Error::Protocol(_))
    ));

    let mut sink = |_: &str| Ok(());
    let mut out = ModelOutput::new(&mut sink);
    for _ in 0..ModelOutput::MAX_PARTS {
        out.text_boundary().unwrap();
        out.text("a").unwrap();
    }
    out.text_boundary().unwrap();
    assert!(out.text("too many").is_err());
    assert!(out.check().is_err());
}

#[cfg(feature = "prompt-image")]
mod media {
    use super::*;
    use ContentType::{Image, Text};

    #[test]
    fn capture_and_forward_without_a_caption() -> Result<()> {
        let spec = response::ResponseSpec::new("m", OutputSpec::allow([Image]).require([Image])?)?;
        let mut capture = spec.stage();
        capture.writer().media(PromptMedia::from(pixel()))?;
        let reply = capture.settle(Ok(ModelReply::answer(Usage::default())))?;
        let mut next = spec.stage();
        let reply = reply.forward(next.writer());
        let result = next.settle(reply)?;
        assert!(matches!(
            result.answer().unwrap().parts().next(),
            Some(Part::Media(_))
        ));
        Ok(())
    }

    // The static, 1x1 PNG used by the HTTP prompt fixtures.
    fn pixel() -> PromptImage {
        PromptImage::png(vec![
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1,
            8, 0, 0, 0, 0, 58, 126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0,
            0, 2, 0, 1, 72, 175, 164, 113, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ])
        .unwrap()
    }

    #[derive(Clone, Copy)]
    enum Fragments {
        Complete,
        Missing,
        Refused,
        Interrupted,
        FalseRefusal,
        Cancel,
    }

    struct Interleaved(Fragments, CancellationToken);

    impl Provider for Interleaved {
        fn preflight(&self, _: ModelIntent<'_>) -> Result<RequestSupport> {
            Ok(RequestSupport::text(false).with_output())
        }

        fn invoke<'a>(&'a self, _: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async move {
                let image = pixel();
                let data = image.bytes();
                let available = out.remaining_bytes();
                let mut parts = out.indexed(3)?;
                // Logical order is image, text, text. Wire and seal order differ.
                parts.start_text(2, 1)?;
                parts.text(2, 0, "!")?;
                parts.start_media(0, "image/png", data.len())?;
                parts.bytes(0, 0, &data[..1])?;
                parts.seal(2)?;
                match self.0 {
                    Fragments::Interrupted => return Err(Error::Cancelled),
                    Fragments::FalseRefusal => return Err(Error::BeforeDispatch("not sent")),
                    Fragments::Cancel => {
                        self.1.cancel();
                        return pending().await;
                    }
                    _ => {}
                }
                let usage = Usage {
                    input_tokens: Some(1),
                    output_tokens: Some(5),
                };
                if matches!(self.0, Fragments::Missing) {
                    return Ok(ModelReply::answer(usage));
                }
                parts.start_text(1, 3)?;
                parts.text(1, 0, "h")?;
                for (i, byte) in data[1..].iter().enumerate() {
                    parts.bytes(0, i + 1, std::slice::from_ref(byte))?;
                }
                parts.text(1, 1, "é")?;
                parts.seal(1)?;
                parts.seal(0)?;
                assert_eq!(out.remaining_bytes(), available - data.len() - 4);
                Ok(if matches!(self.0, Fragments::Refused) {
                    ModelReply::new(Finish::Refused, usage)
                } else {
                    ModelReply::answer(usage)
                })
            })
        }
    }

    #[tokio::test]
    async fn interleaved_output_is_private_until_a_complete_answer() -> Result<()> {
        use Fragments::*;
        let spec = OutputSpec::allow([Image, Text]).require([Image, Text])?;
        for case in [
            Complete,
            Missing,
            Refused,
            Interrupted,
            FalseRefusal,
            Cancel,
        ] {
            let mut options = AgentOptions::new("p", "m");
            options.max_output_bytes = pixel().bytes().len() + 4;
            options.retry.pre_dispatch_retries = 1;
            let stop = CancellationToken::new();
            let mut agent =
                Agent::builder(Arc::new(Interleaved(case, stop.clone())), options).build()?;
            let result = agent
                .generate(Generate::text("go").output(spec), stop.cancelled(), |_| {})
                .await?;
            let turn = result.turn();
            assert_eq!(turn.invocations.len(), 1);
            if matches!(case, Complete) {
                let parts = result.answer().unwrap().parts().collect::<Vec<_>>();
                assert!(matches!(parts.as_slice(),
                    [Part::Media(m), Part::Text("hé"), Part::Text("!")] if m.bytes() == pixel().bytes()));
                assert_eq!(turn.answer, "hé!");
                continue;
            }
            assert!(turn.answer.is_empty() && result.answer().is_none());
            let receipt = &turn.invocations[0];
            match case {
                Missing | FalseRefusal => assert_eq!(receipt.outcome, "stream_rejected"),
                Refused => assert_eq!(turn.outcome, Outcome::Incomplete),
                Interrupted | Cancel => assert_eq!(turn.outcome, Outcome::Cancelled),
                Complete => unreachable!(),
            }
            if matches!(case, Missing | Refused) {
                assert_eq!(receipt.meta.as_ref().unwrap().usage.output_tokens, Some(5));
            }
        }
        Ok(())
    }

    struct EchoParts;
    impl Provider for EchoParts {
        fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
            assert!(intent.options().parts.is_empty());
            Ok(RequestSupport::text(false).with_output())
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            Box::pin(async move {
                assert!(call.admission().is_some());
                let options = call.request().options();
                assert!(options.image.is_none());
                for part in &options.parts {
                    match part {
                        PromptPart::Media(media) => {
                            // Even a provider ignoring a rejected write cannot claim success.
                            let _ = out.media(media.clone());
                        }
                        PromptPart::Text(text) => {
                            out.text_boundary()?;
                            for character in text.chars() {
                                out.text(character.encode_utf8(&mut [0; 4]))?;
                            }
                        }
                    }
                    tokio::task::yield_now().await;
                }
                Ok(ModelReply::answer(Usage {
                    input_tokens: Some(3),
                    output_tokens: Some(2),
                }))
            })
        }
    }

    fn agent() -> Result<Agent> {
        Agent::builder(Arc::new(EchoParts), AgentOptions::new("p", "m")).build()
    }

    #[tokio::test]
    async fn media_first_and_adjacent_parts_borrow_the_accepted_payloads() -> Result<()> {
        let image = PromptMedia::from(pixel());
        let input = [
            Part::media(&image),
            Part::media(&image),
            Part::Text("hé"),
            Part::Text("llo"),
            Part::media(&image),
            Part::Text("!"),
        ];
        let spec = OutputSpec::allow([Text, Image]).require([Text, Image])?;
        let result = agent()?
            .generate(Generate::new(&input).output(spec), pending(), |_| {})
            .await?;
        let answer = result.answer().unwrap();
        let parts = answer.parts().collect::<Vec<_>>();
        assert!(matches!(
            parts.as_slice(),
            [
                Part::Media(_),
                Part::Media(_),
                Part::Text("hé"),
                Part::Text("llo"),
                Part::Media(_),
                Part::Text("!")
            ]
        ));
        for part in parts {
            if let Part::Media(media) = part {
                assert_eq!(media.kind(), Image);
                assert!(std::ptr::eq(media.bytes(), image.bytes()));
            }
        }
        assert_eq!(result.turn().answer, "héllo!");
        Ok(())
    }

    #[tokio::test]
    async fn media_only_and_required_kinds_use_the_actual_answer() -> Result<()> {
        let options = TurnOptions {
            image: Some(pixel()),
            ..Default::default()
        };
        let mut host = agent()?;
        let image = OutputSpec::allow([Image]);
        let result = host
            .generate(options.generate("").output(image), pending(), |_| {})
            .await?;
        assert_eq!(result.turn().outcome, Outcome::Completed);
        assert!(result.turn().answer.is_empty());
        assert!(matches!(
            result.answer().unwrap().parts().next(),
            Some(Part::Media(_))
        ));
        assert!(!host
            .portable_trace()
            .contains(&aw_agent_kernel::turn::Event::TextCompleted));

        let both = OutputSpec::allow([Image, Text]).require([Image, Text])?;
        let result = agent()?
            .generate(options.generate("").output(both), pending(), |_| {})
            .await?;
        assert_eq!(result.turn().outcome, Outcome::Incomplete);
        assert!(result.answer().is_none());
        let result = agent()?
            .generate(options.generate("prefix").output(both), pending(), |_| {})
            .await?;
        let parts = result.answer().unwrap().parts().collect::<Vec<_>>();
        assert!(matches!(
            parts.as_slice(),
            [Part::Text("prefix"), Part::Media(_)]
        ));
        Ok(())
    }

    #[tokio::test]
    async fn a_text_destination_or_exhausted_budget_never_accepts_media() -> Result<()> {
        let image = OutputSpec::allow([Image]);
        let media = PromptMedia::from(pixel());
        let input = [Part::media(&media)];
        let mut limits = AgentOptions::new("p", "m");
        limits.max_output_bytes = media.bytes().len() - 1;
        let small = Agent::builder(Arc::new(EchoParts), limits).build()?;
        for (mut host, spec) in [(agent()?, OutputSpec::default()), (small, image)] {
            let result = host
                .generate(Generate::new(&input).output(spec), pending(), |_| {})
                .await?;
            assert_eq!(result.turn().outcome, Outcome::Failed);
            assert!(result.answer().is_none());
            let receipt = &result.turn().invocations[0];
            assert_eq!(receipt.outcome, "stream_rejected");
            assert_eq!(receipt.meta.as_ref().unwrap().usage.output_tokens, Some(2));
        }
        assert!(agent()?
            .generate(
                Generate::new(&input)
                    .output(image)
                    .deliver(&mut |_| panic!()),
                pending(),
                |_| panic!(),
            )
            .await
            .is_err());
        Ok(())
    }

    #[cfg(feature = "prompt-media")]
    #[tokio::test]
    async fn inspected_tracks_distinguish_audio_and_video_in_the_same_container() -> Result<()> {
        use ContentType::{Audio, Video};
        let audio = PromptMedia::from_bytes(
            include_bytes!("../../../examples/sdk-client/fixtures/silence.webm").to_vec(),
        )
        .unwrap();
        let video = PromptMedia::from_bytes(
            include_bytes!("../../../examples/sdk-client/fixtures/pixel.webm").to_vec(),
        )
        .unwrap();
        let input = [Part::media(&audio), Part::Text("next"), Part::media(&video)];
        let spec = OutputSpec::allow([Audio, Text, Video]).require([Audio, Video])?;
        let result = agent()?
            .generate(Generate::new(&input).output(spec), pending(), |_| {})
            .await?;
        assert!(result
            .answer()
            .unwrap()
            .parts()
            .map(Part::kind)
            .eq([Audio, Text, Video]));
        Ok(())
    }
}
