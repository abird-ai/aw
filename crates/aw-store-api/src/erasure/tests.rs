use super::*;
use aw_agent_core::PrincipalId;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};

fn n(value: u64) -> NonZeroU64 {
    NonZeroU64::new(value).unwrap()
}
const ORIGIN: ErasureOrigin = ErasureOrigin([1; 32]);
fn tree() -> TreeFence {
    TreeFence {
        root: "root".into(),
        generation: n(8),
        membership: [9; 32],
    }
}

// Independent of the image. On prepare all copies lose access immediately,
// even if the submitting host never receives the acknowledgement.
#[derive(Default)]
struct Independent {
    log: Mutex<Vec<Barrier>>,
    offline: AtomicBool,
    stop_after_lookup: aw_agent_core::CancellationToken,
    lose_prepare: AtomicBool,
    lose_confirm: AtomicBool,
}
impl ErasureAuthority for Independent {
    fn reconcile(&self, _: StoreIdentity, after: u64) -> Result<SuppressionPage> {
        if self.offline.load(Ordering::SeqCst) {
            return Err(INCONSISTENT);
        }
        let log = self.log.lock().unwrap();
        Ok(SuppressionPage {
            after,
            high_water: log.len() as u64,
            records: log.iter().skip(after as usize).take(1).cloned().collect(),
        })
    }
    fn enroll(&self, _: StoreIdentity, high: u64) -> Result<()> {
        (self.log.lock().unwrap().len() as u64 == high)
            .then_some(())
            .ok_or(INCONSISTENT)
    }
    fn lookup(
        &self,
        _: StoreIdentity,
        origin: ErasureOrigin,
        key: &OperationKey,
    ) -> Result<Option<Barrier>> {
        if self.offline.load(Ordering::SeqCst) {
            return Err(INCONSISTENT);
        }
        self.stop_after_lookup.cancel();
        Ok(self
            .log
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|b| b.intent.target.origin == origin && &b.intent.key == key)
            .cloned())
    }
    fn prepare(
        &self,
        _: StoreIdentity,
        caller: Maintenance<'_>,
        intent: &ErasureIntent,
    ) -> Result<Barrier> {
        let mut log = self.log.lock().unwrap();
        if !log.is_empty() || writer(caller)? != n(5) {
            return Err(INCONSISTENT);
        }
        let barrier = Barrier {
            intent: intent.clone(),
            generation: n(1),
            confirmed: false,
        };
        log.push(barrier.clone());
        if self.lose_prepare.swap(false, Ordering::SeqCst) {
            return Err(INCONSISTENT);
        }
        Ok(barrier)
    }
    fn confirm(&self, _: StoreIdentity, b: &Barrier, fence: &TreeFence) -> Result<()> {
        let mut log = self.log.lock().unwrap();
        if log.last() != Some(b) || &b.intent.target.tree != fence {
            return Err(INCONSISTENT);
        }
        log.push(Barrier {
            confirmed: true,
            ..b.clone()
        });
        if self.lose_confirm.swap(false, Ordering::SeqCst) {
            return Err(INCONSISTENT);
        }
        Ok(())
    }
}

// Root, owned child and private index share one attachment with a second
// tenant. Only row membership is erased, not that tenant or the settlement.
struct Image {
    row: Mutex<Row>,
    generation: NonZeroU64,
}
struct Row {
    fence: Option<ErasureIntent>,
    items: Vec<&'static str>,
    links: Vec<&'static str>,
    reader: bool,
    settlement: u64,
}
impl Image {
    fn backup(generation: u64) -> Self {
        Self {
            generation: n(generation),
            row: Mutex::new(Row {
                fence: None,
                items: vec!["root", "child", "index"],
                links: vec!["tenant-a", "tenant-b"],
                reader: true,
                settlement: 7,
            }),
        }
    }
    fn disclose_or_continue(&self, authority: &Independent) -> bool {
        let log = authority.log.lock().unwrap();
        log.is_empty()
            && !authority.offline.load(Ordering::SeqCst)
            && self.row.lock().unwrap().fence.is_none()
    }
}
impl ErasureStore for Image {
    fn identity(&self) -> Result<StoreIdentity> {
        Ok(StoreIdentity {
            lineage: [7; 32],
            generation: self.generation,
        })
    }
    fn suppress(&self, _: StoreIdentity, page: &SuppressionPage) -> Result<()> {
        for record in &page.records {
            if record.intent.target.tree != tree() {
                return Err(INCONSISTENT);
            }
            self.row.lock().unwrap().fence = Some(record.intent.clone());
        }
        Ok(())
    }
    fn authorize(
        &self,
        caller: Maintenance<'_>,
        _: Option<&OperationKey>,
    ) -> Result<ErasureOrigin> {
        if caller.principal.as_str() != "owner" || caller.state_writer_epoch.is_some_and(|v| v != 5)
        {
            return Err(INCONSISTENT);
        }
        Ok(ORIGIN)
    }
    fn inspect(&self, _: Maintenance<'_>, root: &str) -> Result<TreeFence> {
        if root != "root" || self.row.lock().unwrap().fence.is_some() {
            return Err(INCONSISTENT);
        }
        Ok(tree())
    }
    fn fence(&self, _: StoreIdentity, caller: Maintenance<'_>, b: &Barrier) -> Result<TreeFence> {
        if writer(caller)? != n(5) || b.intent.target.tree != tree() {
            return Err(INCONSISTENT);
        }
        self.row.lock().unwrap().fence = Some(b.intent.clone());
        Ok(tree())
    }
    fn status(&self, _: StoreIdentity, _: Maintenance<'_>, b: &Barrier) -> Result<ErasureStatus> {
        let row = self.row.lock().unwrap();
        Ok(if !b.confirmed {
            ErasureStatus::Fencing
        } else if row.fence.as_ref() != Some(&b.intent) {
            return Err(INCONSISTENT);
        } else if row.reader {
            ErasureStatus::Blocked(ErasureBlock::ActiveCustody)
        } else if row.items.is_empty() {
            ErasureStatus::Complete
        } else if row.items.len() < 3 {
            ErasureStatus::Cleaning
        } else {
            ErasureStatus::Fenced
        })
    }
    fn erase_session_tree(&self, claim: &ErasureClaim<'_>) -> Result<ErasureStatus> {
        let mut row = self.row.lock().unwrap();
        if claim.writer() != n(5)
            || claim.store() != self.identity()?
            || row.reader
            || row.fence.as_ref() != Some(&claim.barrier().intent)
            || !claim.barrier().confirmed
        {
            return Err(INCONSISTENT);
        }
        for _ in 0..claim.limit().get() {
            match row.items.pop() {
                Some("root") => row.links.retain(|link| *link != "tenant-a"),
                None => break,
                _ => {}
            }
        }
        Ok(if row.items.is_empty() {
            ErasureStatus::Complete
        } else {
            ErasureStatus::Cleaning
        })
    }
}

#[test]
fn irreversible_before_ack_and_suppressed_on_older_images() -> Result<()> {
    use ErasureStatus::*;
    let independent = Independent::default();
    let image = Image::backup(1);
    let host = Erasures::open(&image, &independent)?;
    let owner = PrincipalId::new("owner")?;
    let other = PrincipalId::new("other")?;
    let context = |principal| Maintenance {
        principal,
        agent: "/d:0/i:0/p:0/a:0",
        project: "/d:0/i:0/p:0",
        state_writer_epoch: None,
    };
    let origin = context(&owner);
    let ctx = Maintenance {
        state_writer_epoch: Some(5),
        ..origin
    };
    let key = OperationKey::new("erase:01").unwrap();
    let one = NonZeroUsize::MIN;
    let target = host.inspect(&ctx, "root")?;
    struct Stoppable<'a>(Maintenance<'a>, &'a aw_agent_core::CancellationToken);
    impl ErasureRequest for Stoppable<'_> {
        fn admit(&self) -> Result<Maintenance<'_>> {
            self.check()?;
            Ok(self.0)
        }
        fn check(&self) -> Result<()> {
            if self.1.is_cancelled() {
                Err(Error::Cancelled)
            } else {
                Ok(())
            }
        }
    }
    let request = Stoppable(ctx, &independent.stop_after_lookup);
    assert!(matches!(
        host.begin(request, &key, &target),
        Err(Error::Cancelled)
    ));
    assert!(image.disclose_or_continue(&independent));
    assert!(host.begin(&origin, &key, &target).is_err());
    assert!(host
        .begin(
            &Maintenance {
                state_writer_epoch: Some(4),
                ..origin
            },
            &key,
            &target
        )
        .is_err());
    let mut stale = target.clone();
    stale.tree.generation = n(7);
    assert!(host.begin(&ctx, &key, &stale).is_err());
    assert!(image.disclose_or_continue(&independent));
    independent.lose_prepare.store(true, Ordering::SeqCst);
    assert!(host.begin(&ctx, &key, &target).is_err());
    assert!(!image.disclose_or_continue(&independent));
    assert_eq!(host.status(&ctx, &key)?, Fencing);
    assert!(host.status(&context(&other), &key).is_err());
    assert!(host.begin(&ctx, &key, &stale).is_err());
    independent.lose_confirm.store(true, Ordering::SeqCst);
    assert!(host.advance(&ctx, &key, one).is_err());
    assert_eq!(
        host.advance(&ctx, &key, one)?,
        Blocked(ErasureBlock::ActiveCustody)
    );
    image.row.lock().unwrap().reader = false;
    assert_eq!(host.status(&ctx, &key)?, Fenced);
    assert_eq!(host.advance(&ctx, &key, one)?, Cleaning);
    assert_eq!(image.row.lock().unwrap().items.len(), 2);
    let restored = Image::backup(2);
    for store in [&image, &restored] {
        independent.offline.store(true, Ordering::SeqCst);
        assert!(Erasures::open(store, &independent).is_err());
        assert!(!store.disclose_or_continue(&independent));
        independent.offline.store(false, Ordering::SeqCst);
        let reopened = Erasures::open(store, &independent)?;
        assert!(!store.disclose_or_continue(&independent));
        assert!(reopened.inspect(&ctx, "root").is_err());
        store.row.lock().unwrap().reader = false;
        assert_eq!(
            reopened.advance(&ctx, &key, NonZeroUsize::new(3).unwrap())?,
            Complete
        );
        assert_eq!(reopened.begin(&ctx, &key, &target)?, Complete);
        assert_eq!(reopened.status(&ctx, &key)?, Complete);
        let row = store.row.lock().unwrap();
        assert!(row.items.is_empty());
        assert_eq!(row.links, ["tenant-b"]);
        assert_eq!(row.settlement, 7);
    }
    assert_eq!(independent.log.lock().unwrap().len(), 2);
    Ok(())
}
