//! Layout custody for an explicitly closed-descendant finite Process.
//! Admission is through the original Job exposure owner; release is a
//! separate fact from that Job's terminal status.

use super::layout_use::{self, SandboxLayoutUse};
use crate::{
    coordination::{self, ProcessIdentity, LAYOUT_PROCESS_SCOPE_PREFIX},
    db,
    job_exposure::FiniteLayoutOwner,
    Error, LocalCoordinationLease, Result, SessionStore,
};
use aw_tools::filesystem::runner::ProcessReleaseEvidence;
use rusqlite::{Connection, Transaction, TransactionBehavior};
use sha2::{Digest, Sha256};

fn prefix(path: &str) -> String {
    format!(
        "{LAYOUT_PROCESS_SCOPE_PREFIX}{:x}:",
        Sha256::digest(path.as_bytes())
    )
}

pub(super) fn require_unused_in(conn: &Connection, root: &str, cwd: &str) -> Result<()> {
    let mut busy = db(conn.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM local_coordination_leases
         WHERE scope_kind='execution' AND scope_key GLOB ?1 AND state IN ('active','hazard'))",
    ))?;
    let used = |query: &mut rusqlite::CachedStatement<'_>, path| {
        db(query.query_row([format!("{}*", prefix(path))], |r| r.get::<_, bool>(0)))
    };
    if used(&mut busy, root)? || (cwd != root && used(&mut busy, cwd)?) {
        return Err(Error::Conflict(
            "Sandbox layout still has unresolved Process custody",
        ));
    }
    Ok(())
}

fn scopes(root: &str, cwd: &str, node: &str) -> Vec<String> {
    let node_key = format!("{:x}", Sha256::digest(node.as_bytes()));
    let mut scopes = vec![format!("{}{node_key}", prefix(root))];
    if cwd != root {
        scopes.push(format!("{}{node_key}", prefix(cwd)));
    }
    scopes
}

pub(crate) fn release_unarmed_in(
    tx: &Transaction<'_>,
    process: &ProcessIdentity,
    root: &str,
    cwd: &str,
    node: &str,
) -> Result<()> {
    coordination::release_unarmed_layout_process_leases_in(
        tx,
        process,
        &scopes(root, cwd, node),
        node,
    )
}

pub(crate) struct Claim(ClaimKind);
enum ClaimKind {
    Memory {
        root: String,
        cwd: String,
    },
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
            layout_use::pin_in(tx, &root, &cwd)?;
            return Ok(Self(ClaimKind::Memory { root, cwd }));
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
            ClaimKind::Memory { root, cwd } => {
                Custody::Memory(SandboxLayoutUse::new(store.clone(), root, cwd, false))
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
        if self.armed {
            return Err(Error::Conflict("finite Process layout is already armed"));
        }
        let mut conn = self.store.coordination_connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        self.owner.require_arm_in(&tx)?;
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
                coordination::settle_layout_process_leases_in(&tx, &process, &leases, evidence)?;
                db(tx.commit())
            }
        }
    }
}
