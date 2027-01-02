use super::*;

#[tokio::test]
async fn finite_take_claims_the_exact_cut_once() -> Result<()> {
    use crate::{
        realtime::*, watcher::Update, AccountDescriptor, ContentType, ModelIntent, OutputSpec,
        PromptMedia, ProviderAccounts, RequestSupport,
    };
    struct Camera;
    impl crate::Provider for Camera {
        fn preflight_capture(&self, _: &str, sources: &[Track], _: OutputSpec) -> Result<()> {
            assert!(matches!(sources[0].source, Source::Window { .. }));
            Ok(())
        }
        fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
            assert!(intent.options().parts.is_empty());
            assert!(intent.options().generation.is_none());
            Ok(RequestSupport::text(false).with_output())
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
                    out.text("ok")?;
                } else {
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
    accounts.register(
        AccountDescriptor::personal("live", principal(), "local", ["m".to_owned()]),
        Arc::new(Camera),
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

    let (owner, actor) = runtime_with_microphone(false, true);
    let count = AtomicUsize::new(0);
    let mut session = owner.attach(agent()?, crate::SessionJournal::Memory, |_, _| {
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
    let mut preview = String::new();
    let turn = take
        .seal(stamp.duration)?
        .on_preview(|part| {
            preview.push_str(part);
            Ok(())
        })
        .run_next()
        .await?
        .unwrap();
    assert_eq!(preview, "ok");
    assert_eq!(turn.answer().unwrap().text(), Some("ok"));
    assert!(call.begin_input(nz(6)).is_err());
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
    let input = crate::Input::follow_up("first").attach(video).text("last");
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
