//! Layout custody for an explicitly closed-descendant finite Process.
//! Admission is through the original Job exposure owner; release is a
//! separate fact from that Job's terminal status.

use super::layout_use::{PinnedPaths, SandboxLayoutUse};
use crate::{
    coordination::{self, ProcessIdentity, LAYOUT_PROCESS_SCOPE_PREFIX},
    db,
    job_exposure::FiniteLayoutOwner,
    Error, LocalCoordinationLease, Result, SessionStore,
};
use aw_tools::filesystem::runner::ProcessReleaseEvidence;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use sha2::{Digest, Sha256};

fn scope(path: &str, node: &str) -> String {
    format!(
        "{LAYOUT_PROCESS_SCOPE_PREFIX}{:x}:{node}",
        Sha256::digest(path.as_bytes())
    )
}

fn has_match(conn: &Connection, pattern: &str) -> Result<bool> {
    let mut busy = db(conn.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM local_coordination_leases
         WHERE scope_kind='execution' AND scope_key GLOB ?1 AND state IN ('active','hazard'))",
    ))?;
    db(busy.query_row([pattern], |r| r.get(0)))
}

pub(super) fn has_claims_in(conn: &Connection) -> Result<bool> {
    has_match(conn, "layout-process:*")
}

pub(super) fn require_unused_in(conn: &Connection, root: &str, cwd: &str) -> Result<()> {
    let used = |path| has_match(conn, &scope(path, "*"));
    if used(root)? || (cwd != root && used(cwd)?) {
        return Err(Error::Conflict(
            "Sandbox layout still has unresolved Process custody",
        ));
    }
    Ok(())
}

fn scopes(root: &str, cwd: &str, node: &str) -> Vec<String> {
    let node_key = format!("{:x}", Sha256::digest(node.as_bytes()));
    let mut scopes = vec![scope(root, &node_key)];
    if cwd != root {
        scopes.push(scope(cwd, &node_key));
    }
    scopes
}

pub(crate) fn release_in(
    tx: &Transaction<'_>,
    process: &ProcessIdentity,
    root: &str,
    cwd: &str,
    node: &str,
    operator: Option<&crate::PrincipalId>,
) -> Result<()> {
    coordination::release_layout_process_leases_in(
        tx,
        process,
        &scopes(root, cwd, node),
        node,
        operator,
    )
}

pub(crate) struct Claim(ClaimKind);
enum ClaimKind {
    Memory(PinnedPaths),
    Durable {
        process: ProcessIdentity,
        leases: Vec<LocalCoordinationLease>,
    },
}

impl Claim {
    pub(crate) fn acquire_in(
        tx: &Transaction<'_>,
        process: Option<ProcessIdentity>,
        root: String,
        cwd: String,
        node: &str,
    ) -> Result<Self> {
        let Some(process) = process else {
            let paths = PinnedPaths::acquire_in(tx, root, cwd)?;
            return Ok(Self(ClaimKind::Memory(paths)));
        };
        let leases = coordination::acquire_layout_process_leases_in(
            tx,
            &process,
            &scopes(&root, &cwd, node),
            node,
        )?;
        Ok(Self(ClaimKind::Durable { process, leases }))
    }

    pub(crate) fn bind(
        self,
        store: SessionStore,
        owner: FiniteLayoutOwner,
    ) -> FiniteProcessLayoutUse {
        let custody = match self.0 {
            ClaimKind::Memory(paths) => {
                Custody::Memory(SandboxLayoutUse::new(store.clone(), paths, false))
            }
            ClaimKind::Durable { process, leases } => Custody::Durable { process, leases },
        };
        FiniteProcessLayoutUse {
            store,
            owner,
            custody,
            armed: false,
        }
    }
}

/// The original finite Process layout claim. Dropping it cannot assert
/// physical release. Arm before handing the command to the Process owner.
#[must_use]
pub struct FiniteProcessLayoutUse {
    store: SessionStore,
    owner: FiniteLayoutOwner,
    custody: Custody,
    armed: bool,
}
enum Custody {
    Memory(SandboxLayoutUse),
    Durable {
        process: ProcessIdentity,
        leases: Vec<LocalCoordinationLease>,
    },
}

impl FiniteProcessLayoutUse {
    /// Check the original writer and runnable reservation before arming.
    /// An abandoned armed claim needs factual physical release evidence.
    pub fn arm(&mut self) -> Result<()> {
        self.arm_with(|| ())
    }

    /// Commit the arm before launch and hold the exclusive owner's connection
    /// through synchronous spawn. Never await or reenter the Store here.
    pub fn arm_with(&mut self, launch: impl FnOnce()) -> Result<()> {
        if self.armed {
            return Err(Error::Conflict("finite Process layout is already armed"));
        }
        let mut conn = self.store.coordination_connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        self.owner.require_launch_in(&tx)?;
        if let Custody::Durable { process, leases } = &mut self.custody {
            let node = coordination::arm_layout_process_leases_in(&tx, process, leases)?;
            db(tx.commit())?;
            for lease in leases {
                lease.run_id = Some(node.clone());
            }
        } else {
            db(tx.commit())?;
        }
        self.armed = true;
        launch();
        drop(conn);
        Ok(())
    }

    /// Only the original runner may report factual no-start or permanent
    /// closed-scope emptiness. Unknown retains the complete layout claim.
    pub fn settle(self, evidence: Option<ProcessReleaseEvidence>) -> Result<()> {
        if evidence == Some(ProcessReleaseEvidence::ClosedScopeEmpty) && !self.armed {
            return Err(Error::Denied("finite Process layout was not armed"));
        }
        match self.custody {
            Custody::Memory(pin) => {
                if evidence.is_some() {
                    pin.release();
                }
                Ok(())
            }
            Custody::Durable { process, leases } => {
                let mut conn = self.store.coordination_connection()?;
                let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
                coordination::settle_layout_process_leases_in(
                    &tx, &process, &leases, self.armed, evidence,
                )?;
                db(tx.commit())
            }
        }
    }
}
