use super::*;

#[tokio::test]
async fn finite_take_claims_the_exact_cut_once() -> Result<()> {
    use crate::{
        realtime::*, watcher::Update, AccountDescriptor, ContentType, ModelIntent, OutputSpec,
        PromptMedia, ProviderAccounts, RequestSupport,
    };
    struct Camera(Arc<tokio::sync::Notify>);
    impl crate::Provider for Camera {
        fn preflight_capture(&self, _: &str, sources: &[Track], _: OutputSpec) -> Result<()> {
            assert!(matches!(sources[0].source, Source::Window { .. }));
            Ok(())
        }
        fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
            assert!(intent.options().parts.is_empty());
            assert!(intent.options().generation.is_none());
            Ok(RequestSupport::text(true).with_output())
        }
        fn invoke<'a>(
            &'a self,
            call: crate::ModelCall<'a>,
            out: &'a mut crate::ModelOutput<'_>,
        ) -> crate::ModelFuture<'a> {
            Box::pin(async move {
                call.require_admission()?.revalidate()?;
                let request = call.request();
                let Some(cut) = request.timeline() else {
                    assert!(request.tools().is_empty());
                    assert!(matches!(request.options().parts.as_slice(),
                        [crate::PromptPart::Text(before), crate::PromptPart::Media(_), crate::PromptPart::Text(after)]
                        if before == "first" && after == "last"));
                    out.text("ordered")?;
                    return Ok(crate::ModelReply::answer(crate::Usage::default()));
                };
                assert_eq!(cut.segments()[0].track, nz(1));
                if cut.tracks().len() > 1 {
                    assert_eq!(cut.points()[0].at, cut.frames(nz(1)).unwrap()[0]);
                    assert_eq!(cut.segments()[1].part, 1);
                    assert!(
                        matches!(request.options().parts.last(),Some(crate::PromptPart::Text(s)) if s=="why?")
                    );
                    assert_eq!(request.guide_window("highlight"), Some(nz(1)));
                    let proposed = request
                        .messages()
                        .iter()
                        .filter(|m| m.role == crate::Role::Tool)
                        .count();
                    if proposed < 2 {
                        // The first proposal references a frame outside this cut.
                        let frame = 1 - proposed;
                        return crate::ModelReply::calls(
                            vec![crate::ToolCall {
                                id: format!("show{proposed}"),
                                name: "highlight".into(),
                                arguments: serde_json::json!({"take":cut.key(),"window":1,"frame":frame,"x":3,"y":4}),
                            }],
                            Default::default(),
                        );
                    }
                    self.0.notified().await;
                    out.text("ok")?;
                } else {
                    assert!(request.tools().is_empty());
                    let crate::PromptPart::Media(video) = &request.options().parts[0] else {
                        panic!()
                    };
                    out.media(video.clone())?;
                }
                Ok(crate::ModelReply::answer(crate::Usage::default()))
            })
        }
    }
    let accounts = ProviderAccounts::new("local")?;
    let painted = Arc::new(tokio::sync::Notify::new());
    accounts.register(
        AccountDescriptor::personal("live", principal(), "local", ["m".to_owned()]),
        Arc::new(Camera(painted.clone())),
    )?;
    let selected = accounts.select(&principal(), "live", "m")?;
    let agent = || Agent::builder().provider(selected.clone()).build();
    let mic = Track {
        id: nz(2),
        source: Source::Microphone,
        bytes: 100_000,
    };
    let window = Track {
        id: nz(1),
        source: Source::Window {
            width: 16.try_into().unwrap(),
            height: 16.try_into().unwrap(),
        },
        bytes: 100_000,
    };
    let (limited, _) = runtime_with_scope(false);
    assert!(limited
        .attach(agent()?, crate::SessionJournal::Memory, |_, _| Ok(()))?
        .conversation(&selected)
        .input(mic)
        .open(|_| Ok(()))
        .is_err());

    let (owner, actor) = runtime_with_audio(false, true, true);
    let count = AtomicUsize::new(0);
    let mut enabled = agent()?;
    enabled.register_host_tool(Arc::new(Guide::new("highlight")))?;
    let mut session = owner.attach(enabled, crate::SessionJournal::Memory, |_, _| {
        count.fetch_add(1, Ordering::Relaxed);
        Ok(())
    })?;
    let mut view = session.watch()?;
    let cursor = view.cursor();
    assert!(matches!(view.next().await?, Some(Update::Snapshot(_))));
    let video = PromptMedia::from_bytes(
        include_bytes!("../../../../../examples/sdk-client/fixtures/pixel.webm").to_vec(),
    )
    .unwrap();
    let audio = PromptMedia::from_bytes(
        include_bytes!("../../../../../examples/sdk-client/fixtures/silence.webm").to_vec(),
    )
    .unwrap();
    let stamp = Stamp {
        start: Duration::ZERO,
        duration: Duration::from_secs(1),
        uncertainty: Duration::ZERO,
    };
    let mut call = session
        .conversation(&selected)
        .input(window)
        .input(mic)
        .input(Track {
            id: nz(3),
            source: Source::Pointer { window: window.id },
            bytes: 0,
        })
        .open(|route| {
            assert_eq!(route.identity.model, "m");
            Ok(())
        })?;
    let fill = |take: &mut Take<'_, '_>| -> Result<()> {
        take.push(
            mic.id,
            Stamp {
                duration: Duration::from_millis(28),
                ..stamp
            },
            audio.clone(),
        )?;
        take.push_window(window.id, stamp, video.clone(), vec![Duration::ZERO])?;
        take.point(Point {
            pointer: nz(3),
            at: Duration::ZERO,
            x: 0,
            y: 0,
        })?;
        take.text("why?")
    };
    owner.send(control(actor, 1, ControlKind::Freeze(Scope::Actor)), 1)?;
    let mut take = call.begin_input(nz(2))?;
    fill(&mut take)?;
    assert!(take.submit(stamp.duration).await.is_err());
    assert_eq!(owner.pending()?, 0);
    owner.send(control(actor, 3, ControlKind::Resume(Scope::Actor)), 1)?;
    let mut take = call.begin_input(nz(4))?;
    fill(&mut take)?;
    assert!(take.submit(Duration::from_millis(90)).await.is_err());
    let mut take = call.begin_input(nz(5))?;
    fill(&mut take)?;
    // Inside the clip but not a frame presentation timestamp.
    take.point(Point {
        pointer: nz(3),
        at: Duration::from_millis(20),
        x: 1,
        y: 1,
    })?;
    assert!(matches!(
        take.submit(stamp.duration).await,
        Err(Error::Conflict(_))
    ));
    let mut take = call.begin_input(nz(6))?;
    fill(&mut take)?;
    let mut overlay = take.guide("highlight", window.id)?;
    let mut preview = String::new();
    let drive = take
        .seal(stamp.duration)?
        .on_preview(|part| {
            preview.push_str(part);
            Ok(())
        })
        .run_next();
    let (turn, mark) = timeout(Duration::from_secs(3), async {
        tokio::try_join!(drive, async {
            let mark = overlay
                .next()
                .await?
                .ok_or(Error::Conflict("missing highlight"))?;
            painted.notify_one();
            Ok(mark)
        })
    })
    .await
    .unwrap()?;
    let turn = turn.unwrap();
    assert_eq!(
        mark,
        Mark {
            take: nz(6),
            window: window.id,
            frame: 0,
            at: Duration::ZERO,
            x: 3,
            y: 4
        }
    );
    assert_eq!(turn.record().tool_records[0].status, ToolStatus::Denied);
    assert_eq!(turn.record().tool_records[1].status, ToolStatus::Succeeded);
    assert!(overlay.current()?.is_none());
    assert!(overlay.next().await?.is_none());
    assert_eq!(preview, "ok");
    assert_eq!(turn.answer().unwrap().text(), Some("ok"));
    assert!(call.begin_input(nz(6)).is_err());
    let audio_allowed = std::cell::Cell::new(true);
    let (words, mut speech) = call.speech(&turn, 0, nz(10), |_, _, kind| {
        if kind == ContentType::Audio && !audio_allowed.get() {
            return Err(Error::Denied("muted"));
        }
        Ok(())
    })?;
    assert_eq!(words, "ok");
    speech.queued_through(20)?;
    audio_allowed.set(false);
    assert!(speech.presented_through(1).is_err());
    assert_eq!(speech.position(), 0);
    let allowed = std::cell::Cell::new(true);
    let (_, mut display) = call.present(&turn, 0, nz(9), |_, _, _| {
        allowed
            .get()
            .then_some(())
            .ok_or(Error::Denied("endpoint revoked"))
    })?;
    display.queued_through(3)?;
    assert!(display.presented_through(4).is_err());
    display.presented_through(1)?;
    assert!(call
        .select_inputs(&[Track {
            bytes: 20,
            ..window
        }])
        .is_err());
    display.check()?;
    allowed.set(false);
    assert!(matches!(
        display.presented_through(2),
        Err(Error::Denied(_))
    ));
    call.select_inputs(&[window])?;
    assert!(matches!(
        display.presented_through(2),
        Err(Error::Cancelled)
    ));
    assert_eq!(display.position(), 1);
    assert!(call.select_inputs(&[window, mic]).is_err());
    assert!(call.present(&turn, 0, nz(9), |_, _, _| Ok(())).is_err());
    let stop = call.cancellation();
    let mut take = call.begin_input(nz(7))?;
    take.push(window.id, stamp, video.clone())?;
    stop.cancel();
    assert!(take.submit(stamp.duration).await.is_err());
    drop(call);
    assert!(matches!(
        session.watch()?.after(&cursor).next().await?,
        Some(Update::Gap)
    ));

    let mut call = session
        .conversation(&selected)
        .input(window)
        .response(OutputSpec::allow([ContentType::Video]).require([ContentType::Video])?)
        .open(|_| Ok(()))?;
    let mut take = call.begin_input(nz(8))?;
    take.push(window.id, stamp, video.clone())?;
    let turn = take.submit(stamp.duration).await?;
    assert_eq!(turn.record().id, 2);
    assert!(call.speech(&turn, 0, nz(10), |_, _, _| Ok(())).is_err());
    assert_eq!(
        turn.answer().unwrap().parts().next().unwrap().kind(),
        ContentType::Video
    );
    assert_eq!(count.load(Ordering::Relaxed), 2);
    timeout(Duration::from_secs(2), async {
        loop {
            match view.next().await? {
                Some(Update::Model { turn: 2, .. }) => return Ok(()),
                None | Some(Update::Gap) => return Err(Error::Conflict("lost live observation")),
                _ => {}
            }
        }
    })
    .await
    .unwrap()?;
    drop(call);
    let mut input = crate::Input::follow_up("first")
        .text("discard")
        .attach(video);
    input.replace_parts(1..2, vec![crate::InputPart::Text("last".into())])?;
    input.move_part(2, 1)?;
    assert!(input.replace_parts(0..3, vec![]).is_err());
    assert!(input
        .replace_parts(1..2, vec![crate::InputPart::Text(String::new())])
        .is_err());
    let turn = session
        .turn(&selected)
        .input(nz(9), input)?
        .run_next()
        .await?
        .unwrap();
    assert_eq!(turn.record().prompt, "first\n[attachment video/webm]\nlast");
    assert_eq!(turn.answer().unwrap().text(), Some("ordered"));
    Ok(())
}
