//! Opt-in local comparison; never assert elapsed time.
mod width;
use super::*;
use aw_agent_core::AgentEvent;
use std::time::{Duration, Instant};

async fn admission(agent: &mut Agent) -> Result<Duration> {
    let mut admitted = None;
    let start = Instant::now();
    let turn = agent
        .prompt("hello")
        .on_output(|event| {
            if matches!(event, AgentEvent::Started { .. }) {
                admitted = Some(start.elapsed());
            }
            Ok(())
        })
        .await?
        .into_record();
    assert_eq!(turn.outcome, Outcome::Completed);
    assert_eq!(turn.answer, "[SDK fixture, not an LLM] echo: hello");
    admitted.ok_or_else(|| "missing Turn start".into())
}

fn median_us(samples: &mut [Duration]) -> u128 {
    samples.sort_unstable();
    samples[samples.len() / 2].as_micros()
}

#[tokio::test]
#[ignore = "set AW_TIMING_DIR to a fresh private directory; reports local timings"]
async fn admission_and_observation() -> Result<()> {
    let dir = std::env::var_os("AW_TIMING_DIR").ok_or("set AW_TIMING_DIR")?;
    let dir = Path::new(&dir).canonicalize()?;
    let store = empty_store(&dir)?;
    let caller = PrincipalId::new("local")?;
    let provider = Arc::new(LocalFixture);
    let (plain, a, project) = receiver(&store, &dir, &caller, provider.clone())?;
    let (mut bound, b, other_project) = receiver(&store, &dir, &caller, provider)?;
    assert_eq!(project, other_project);
    let ctx = [
        CallContext::from_trusted_host(&caller, &a, &project)?,
        CallContext::from_trusted_host(&caller, &b, &project)?,
    ];
    let service = Service::from_store(store);
    let harnesses = service.harnesses();
    let default = default_definition();
    let custom_route = ComponentRef {
        revision: "v2".into(),
        ..default.route.clone()
    };
    let native = installation(&bound, &caller, &default, &custom_route)?
        .prepare(default.clone())?
        .prepared
        .ok_or("missing native components")?;
    let revision = harnesses.prepare(&ctx[1], "timing", default)?.revision;
    let binding = harnesses.bind_native(&ctx[1], &b, revision.as_str(), &native, &mut bound)?;

    let mut agents = [plain, bound];
    let turns = [format!("{a}/t:1"), format!("{b}/t:1")];
    let mut starts = [vec![], vec![]];
    for round in 1..=48 {
        for i in [round % 2, 1 - round % 2] {
            let elapsed = admission(&mut agents[i]).await?;
            if matches!(round, 2..=16 | 34..=48) {
                starts[i].push(elapsed);
            }
        }
        if matches!(round, 16 | 48) {
            let mut reads = [vec![], vec![]];
            for sample in 0..32 {
                for i in [sample % 2, 1 - sample % 2] {
                    let start = Instant::now();
                    let found = harnesses.for_turn(&ctx[i], &turns[i])?;
                    let elapsed = start.elapsed();
                    assert_eq!(found.as_ref(), (i == 1).then_some(&binding));
                    if sample > 0 {
                        reads[i].push(elapsed);
                    }
                }
            }
            for (i, arm) in ["unbound", "bound"].into_iter().enumerate() {
                println!(
                    "turns={round} {arm}: start_us={} for_turn_us={}",
                    median_us(&mut starts[i]),
                    median_us(&mut reads[i])
                );
                starts[i].clear();
            }
        }
    }
    Ok(())
}
