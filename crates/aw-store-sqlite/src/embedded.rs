//! Embedded admission only. Never open an application database as a State
//! directory. The owner provisions a compatible projection and holds the lock.
use aw_agent_core::{Error, Result};
use aw_store_api::admission::{AdmissionStatus, Intent, Namespace, Writer};
use rusqlite::{params, Transaction, TransactionState};

pub struct EmbeddedSqlite(Namespace);

impl EmbeddedSqlite {
    pub fn new(namespace: Namespace) -> Self {
        Self(namespace)
    }
    pub fn in_transaction<'a, 'c>(&'a self, tx: &'a Transaction<'c>) -> Invocations<'a, 'c> {
        Invocations {
            namespace: &self.0,
            tx,
        }
    }
}

pub struct Invocations<'a, 'c> {
    namespace: &'a Namespace,
    tx: &'a Transaction<'c>,
}

impl Invocations<'_, '_> {
    fn require_write(&self) -> Result<()> {
        if self.tx.is_autocommit()
            || self
                .tx
                .transaction_state(Some("main"))
                .map_err(|_| Error::Storage("cannot verify application transaction"))?
                != TransactionState::Write
        {
            return Err(Error::Denied(
                "admission requires an application write transaction",
            ));
        }
        Ok(())
    }

    /// Hold the application writer fence for local workflow transitions.
    /// Does not authorize access to a ticket, Session or delivery.
    pub fn check_writer(&self, writer: &Writer) -> Result<()> {
        self.require_write()?;
        if self.namespace != writer.namespace() {
            return Err(Error::Denied("writer belongs to another Store"));
        }
        self.tx
            .query_one(
                "SELECT 1 FROM main.aw_writers WHERE store_id=?1 AND tenant=?2
            AND principal=?3 AND generation=?4 AND enabled=1 LIMIT 2",
                params![
                    self.namespace.store(),
                    self.namespace.tenant(),
                    writer.principal().as_str(),
                    writer.generation()
                ],
                |_| Ok(()),
            )
            .map_err(|_| Error::Denied("application writer is not current"))
    }

    /// Returns a provisional result only. Roll back on any error. Only the
    /// caller can acknowledge a definite commit; an unknown outcome needs lookup.
    pub fn admit(&self, intent: &Intent, reservation: &str) -> Result<()> {
        self.require_write()?;
        if self.status(intent, reservation)? != AdmissionStatus::Reserved {
            return Err(Error::Conflict("operation already admitted"));
        }
        let changed = self
            .tx
            .execute(
                "UPDATE main.aw_invocations SET admitted=1
             WHERE store_id=?1 AND tenant=?2 AND operation=?3 AND admitted=0",
                params![
                    self.namespace.store(),
                    self.namespace.tenant(),
                    intent.operation()
                ],
            )
            .map_err(|_| Error::Storage("cannot admit reserved invocation"))?;
        if changed != 1 {
            return Err(Error::Conflict("invocation reservation changed"));
        }
        Ok(())
    }

    pub fn status(&self, i: &Intent, reservation: &str) -> Result<AdmissionStatus> {
        i.check_reservation(self.namespace, reservation)?;
        let mut stmt=self.tx.prepare(
            "SELECT i.admitted FROM main.aw_invocations i
             JOIN main.aw_writers w ON (w.store_id,w.tenant,w.principal)=(i.store_id,i.tenant,i.principal)
             WHERE i.store_id=?1 AND i.tenant=?2 AND i.principal=?3 AND w.generation=?4
             AND i.generation=?4 AND i.operation=?5 AND i.reservation=?6
             AND i.session_id=?7 AND i.branch_id=?8 AND i.turn_id=?9 AND i.ordinal=?10
             AND i.request=?11 AND i.intent=?12 AND w.enabled=1 LIMIT 2")
             .map_err(|_|Error::Storage("incompatible application admission projection"))?;
        let admitted: i64 = stmt
            .query_one(
                params![
                    self.namespace.store(),
                    self.namespace.tenant(),
                    i.writer().principal().as_str(),
                    i.writer().generation(),
                    i.operation(),
                    reservation,
                    i.scope().session_id,
                    i.scope().branch_id,
                    i.turn(),
                    i.ordinal(),
                    i.request(),
                    i.entry()
                ],
                |r| r.get(0),
            )
            .map_err(|_| Error::Denied("writer or original reservation does not match"))?;
        match admitted {
            0 => Ok(AdmissionStatus::Reserved),
            1 => Ok(AdmissionStatus::Admitted),
            _ => Err(Error::Storage("invalid invocation admission state")),
        }
    }
}
