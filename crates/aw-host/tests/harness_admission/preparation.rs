use super::{
    base_definition, harness_session, CallContext, FrozenComponents, PrincipalId, Service,
};
use aw_agent_core::{CancellationToken, Error};
use aw_control::{OperationKey, OperationReceipt, OperationRef, PreparationSummary};
use aw_store::HostOperationReceipt;
use std::time::Duration;
use tokio::{sync::Semaphore, time::Instant};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

#[test]
fn one_admission_projects_original_key_and_candidate_with_current_readiness() -> Result {
    let s = harness_session();
    let ctx = CallContext::from_trusted_host(&s.caller, &s.canonical, &s.project)?;
    let service = Service::from_store(s.store.clone());
    let harnesses = service.harnesses();
    let graph = base_definition();
    let all = FrozenComponents::new(graph.components.clone(), ())?;
    let mut pins = graph.components.clone();
    pins.retain(|b| b.component != graph.route);
    let partial = FrozenComponents::new(pins, ())?;
    let expected = OperationRef {
        origin_agent_ref: aw_control::AgentRef::new(&s.canonical)?,
        operation_key: OperationKey::new("prepare")?,
    };
    let mut first = None;
    for (inventory, ready) in [(&partial, false), (&all, true)] {
        let stop = CancellationToken::new();
        let budget = Semaphore::new(1);
        let charge = || {
            budget
                .try_acquire()
                .map(|p| p.forget())
                .map_err(|_| Error::Limit("one call"))
        };
        let call = ctx.for_request(&stop, Instant::now() + Duration::from_secs(30), &charge);
        let native = harnesses.prepare_native(call, "prepare", graph.clone(), inventory)?;
        assert_eq!(budget.available_permits(), 0);
        let Some(HostOperationReceipt::HarnessPrepare(owner)) =
            service.operations().get(&ctx, "prepare")?
        else {
            panic!("lost original custody")
        };
        assert_eq!(first.get_or_insert_with(|| owner.clone()), &owner);
        let candidate = harnesses.get(&ctx, owner.revision.as_str())?;
        let bytes = serde_json::to_vec(&native.portable_receipt())?;
        let mut portable = OperationReceipt::<PreparationSummary>::decode_for(&bytes, &expected)?;
        portable.validate_preparation_for(&expected, &owner, &candidate)?;
        let mut substituted = candidate.clone();
        substituted.definition.name.push('!');
        assert!(portable
            .validate_preparation_for(&expected, &owner, &substituted)
            .is_err());
        let mut forged: serde_json::Value = serde_json::from_slice(&bytes)?;
        forged["value"]["preparation_ref"] = "invented".into();
        assert!(serde_json::from_value::<OperationReceipt<PreparationSummary>>(forged).is_err());
        match (portable.value.as_mut().unwrap(), native.prepared()) {
            (PreparationSummary::Ready { .. }, Some(closure)) => {
                assert!(ready);
                assert_eq!(closure.digest(), owner.digest);
                assert_eq!(closure.definition(), &candidate.definition);
            }
            (PreparationSummary::Unavailable { missing, .. }, None) => {
                assert!(!ready);
                assert_eq!(missing.as_slice(), std::slice::from_ref(&graph.route));
                missing[0].revision = "outside-candidate".into();
                assert!(portable
                    .validate_preparation_for(&expected, &owner, &candidate)
                    .is_err());
            }
            _ => panic!("native custody differs from portable readiness"),
        }
    }
    assert!(harnesses.binding(&ctx, &s.canonical)?.is_none());
    Ok(())
}

#[test]
fn manifest_refusal_leaves_publication_inspectable_but_confers_no_authority() -> Result {
    let s = harness_session();
    let ctx = CallContext::from_trusted_host(&s.caller, &s.canonical, &s.project)?;
    let service = Service::from_store(s.store.clone());
    let harnesses = service.harnesses();
    let before = service.agents().get(&ctx, ".")?;
    let graph = base_definition();
    // Exact root is installed, but its dependencies differ. This is not a missing pin.
    let mut pins = graph.components.clone();
    pins.iter_mut()
        .find(|b| b.component == graph.route)
        .unwrap()
        .dependencies
        .push(graph.context.clone());
    let installed = FrozenComponents::new(pins, ())?;
    assert!(matches!(
        harnesses.prepare_native(&ctx, "mismatch", graph.clone(), &installed),
        Err(Error::Config(_))
    ));
    let Some(HostOperationReceipt::HarnessPrepare(receipt)) =
        service.operations().get(&ctx, "mismatch")?
    else {
        panic!("native refusal erased publication")
    };
    assert_eq!(receipt.digest, graph.clone().normalize()?.digest()?);
    let stranger = PrincipalId::new("other")?;
    let denied = CallContext::from_trusted_host(&stranger, &s.canonical, &s.project)?;
    assert!(matches!(
        harnesses.prepare_native(&denied, "mismatch", graph, &installed),
        Err(Error::Denied(_))
    ));
    assert!(harnesses.binding(&ctx, &s.canonical)?.is_none());
    assert_eq!(service.agents().get(&ctx, ".")?, before);
    Ok(())
}
