//! File change detail stays with its native source. Generic Event consumers see immutable markers.
use super::*;
use aw_control::{
    events::{EventFact, EventSubject},
    sources::{ChangeStream, FileChange},
};
use rusqlite::Transaction;

fn subject(job: &str) -> Result<EventSubject> {
    EventSubject::from_resource_ref(job, "changed")
        .map_err(|_| Error::Storage("invalid file change subject"))
}

pub(super) fn stream(job: &str, checkpoint: String) -> Result<ChangeStream> {
    Ok(ChangeStream {
        subject: subject(job)?,
        after: checkpoint
            .try_into()
            .map_err(|_| Error::Storage("invalid file stream checkpoint"))?,
    })
}

pub(super) fn start_stream(
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    origin: &str,
    job: &str,
) -> Result<ChangeStream> {
    let (parent, _) = job
        .rsplit_once('/')
        .ok_or(Error::Storage("missing file Job parent"))?;
    let (_, turn) = canonical_target(parent, true)?;
    if matches!(
        crate::event_causal::descendant_event_scope(tx, job, turn, actor)?,
        crate::event_causal::DescendantEventScope::Exhausted { .. }
    ) {
        return Err(Error::Denied("file source causal budget exhausted"));
    }
    let subject = subject(job)?;
    let token = crate::event_read::starting_checkpoint(tx, actor, origin, subject.as_str())?;
    stream(job, token)
}

fn bound_job(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    job: &str,
    binding: &[u8; 32],
) -> Result<SourceJob> {
    let row = row_in(c, job)?.ok_or(Error::Denied("file source unavailable"))?;
    if row.created_by != caller.as_str()
        || row.source_binding.as_ref() != Some(binding)
        || canonical_target(&row.parent_turn_ref, true)?.0 != origin
    {
        return Err(Error::Denied("original file source binding required"));
    }
    Ok(row)
}

/// Return whether the exact authorized watch is still waiting.
pub(crate) fn authorize_stream_in(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    job: &str,
    binding: &[u8; 32],
) -> Result<bool> {
    let (access, writer) = source_control_authority(c, caller, origin)?;
    db(c.query_row(
        "SELECT state='waiting' FROM durable_source_jobs
         WHERE job_ref=?1 AND origin_ref=?2 AND created_by=?3 AND source_binding=?4
           AND access_generation=?5 AND writer_epoch=?6 AND start_checkpoint IS NOT NULL",
        params![
            job,
            origin,
            caller.as_str(),
            binding.as_slice(),
            access.as_slice(),
            writer
        ],
        |r| r.get(0),
    )
    .optional())?
    .ok_or(Error::Denied("original watch stream unavailable"))
}

impl SessionStore {
    /// Check the issuing watch and its original access generation and writer epoch
    /// before releasing a replay result, including an empty page or checkpoint.
    pub fn authorize_file_change_stream(
        &self,
        caller: &PrincipalId,
        origin: &str,
        job: &aw_control::SourceJobRef,
        binding: &[u8; 32],
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        authorize_stream_in(&tx, caller, origin, job.as_str(), binding).map(drop)
    }

    /// Recheck the native driver's original authority before observing the layout.
    /// Terminal Jobs stop the driver without requiring a live Project.
    pub fn file_source_waiting(
        &self,
        caller: &PrincipalId,
        origin: &str,
        job: &str,
        binding: &[u8; 32],
    ) -> Result<bool> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        // Keep conditions and opaque stream checkpoints out of the readiness loop.
        let mut query = db(tx.prepare_cached(
            "SELECT parent_turn_ref,access_generation,writer_epoch,state='waiting'
             FROM durable_source_jobs
             WHERE job_ref=?1 AND origin_ref=?2 AND created_by=?3 AND source_binding=?4",
        ))?;
        let (parent, original, waiting): (String, _, bool) = db(query
            .query_row(
                params![job, origin, caller.as_str(), binding.as_slice()],
                |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?), r.get(3)?)),
            )
            .optional())?
        .ok_or(Error::Denied("original file source binding required"))?;
        if waiting {
            authorize_driver_in(&tx, caller, origin, &parent, original, true)?;
        }
        Ok(waiting)
    }

    /// Original native producer, under its captured read grant. One batch commits together.
    pub fn append_file_changes(
        &self,
        caller: &PrincipalId,
        origin: &str,
        job: &str,
        binding: &[u8; 32],
        batch: &[FileChange],
    ) -> Result<()> {
        self.append_file_changes_with_delivery(caller, origin, job, binding, batch)
            .map(drop)
    }

    /// Publish the batch and report whether the native producer should continue a bounded delivery scan.
    pub fn append_file_changes_with_delivery(
        &self,
        caller: &PrincipalId,
        origin: &str,
        job: &str,
        binding: &[u8; 32],
        batch: &[FileChange],
    ) -> Result<bool> {
        if batch.is_empty() || batch.len() > 256 {
            return Err(Error::Limit("file change batch needs 1..256 entries"));
        }
        let mut c = self.connection()?;
        let mut tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let row = bound_job(&tx, caller, origin, job, binding)?;
        if row.state != SourceJobState::Waiting {
            return Err(Error::Conflict("file watch has settled"));
        }
        let SourceCondition::Changes(filter) = &row.condition else {
            return Err(Error::Denied("file change batch requires a standing watch"));
        };
        authorize_settlement(&tx, caller, origin, &row)?;
        let (_, turn) = canonical_target(&row.parent_turn_ref, true)?;
        let mut insert = db(tx.prepare_cached(
            "INSERT INTO file_change_details(event_id,data)
             SELECT event_id,?1 FROM event_projection_index WHERE source_ref=?2 AND event_rev=?3 AND event_name='changed'"
        ))?;
        for change in batch {
            change
                .validate()
                .map_err(|_| Error::Protocol("invalid file change detail"))?;
            if !filter.includes(change) {
                return Err(Error::Protocol("file change outside selected watch events"));
            }
            let revision = emit_from(
                &tx,
                job,
                SystemOrigin::Source(caller, turn),
                &[SystemEvent::new("changed")],
            )?
            .ok_or(Error::Storage("file change marker unavailable"))?;
            if db(insert.execute(params![crate::json(change)?, job, revision]))? != 1 {
                return Err(Error::Denied("file source causal budget exhausted"));
            }
        }
        drop(insert);
        // Admit immediately deliverable markers with their publication. Isolate a
        // failed delivery so its durable scan can retry without losing file facts.
        let stream = row
            .stream
            .as_ref()
            .ok_or(Error::Storage("standing watch stream unavailable"))?;
        let pending = Self::directory_watch_delivery_pending(&tx, origin, &stream.subject)?;
        let mut more = false;
        if pending {
            let delivery = db(tx.savepoint())?;
            match Self::deliver_directory_watch_in(
                &delivery,
                caller,
                origin,
                &stream.subject,
                binding,
                batch.len(),
            ) {
                Ok(run) => {
                    more = run;
                    db(delivery.commit())?;
                }
                Err(_) => db(delivery.finish())?,
            }
        }
        db(tx.commit())?;
        self.signal_event_wake();
        Ok(more)
    }

    /// Retry one bounded window under the original live watch grant after a blocked delivery.
    pub fn reconcile_directory_watch_delivery(
        &self,
        caller: &PrincipalId,
        origin: &str,
        job: &str,
        binding: &[u8; 32],
    ) -> Result<bool> {
        let mut c = self.connection()?;
        let subject = subject(job)?;
        {
            let read = db(c.transaction())?;
            authorize_stream_in(&read, caller, origin, job, binding)?;
            if !Self::directory_watch_delivery_pending(&read, origin, &subject)? {
                return Ok(false);
            }
        }
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let more = Self::deliver_directory_watch_in(&tx, caller, origin, &subject, binding, 32)?;
        db(tx.commit())?;
        Ok(more)
    }

    /// Close an unusable driver without releasing observations. Native custody is
    /// identified by the original binding even if the user's read grant was revoked.
    pub fn fail_file_source_job(
        &self,
        caller: &PrincipalId,
        origin: &str,
        job: &str,
        binding: &[u8; 32],
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let mut row = bound_job(&tx, caller, origin, job, binding)?;
        let (session, _) = agent_owner::key_for_ref(&tx, origin)?;
        let epoch: u64 = db(tx.query_row(
            "SELECT writer_epoch FROM durable_source_jobs WHERE job_ref=?1",
            [job],
            |r| r.get(0),
        ))?;
        crate::workspace_writer::verify_writer_epoch_for_session(&tx, &session, epoch)?;
        settle(&tx, &mut row, caller, SourceJobState::Failed)?;
        db(tx.commit())?;
        self.signal_event_wake();
        Ok(())
    }

    /// Attach immutable details to an already-authorized Event page. The native
    /// caller holds the current origin's scoped read grant throughout this call.
    pub fn project_file_change_details(
        &self,
        caller: &PrincipalId,
        origin: &str,
        binding: &[u8; 32],
        facts: &mut [EventFact],
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let (access_generation, writer_epoch) = source_control_authority(&tx, caller, origin)?;
        let mut detail = db(tx.prepare_cached(
            "SELECT d.data FROM file_change_details d
             JOIN event_projection_index e USING(event_id)
             JOIN durable_source_jobs j ON j.job_ref=e.source_ref
             WHERE e.event_id=?1 AND e.subject=?2 AND e.event_rev=?3 AND e.event_name='changed'
               AND j.origin_ref=?4 AND j.created_by=?5 AND j.source_binding=?6
               AND j.access_generation=?7 AND j.writer_epoch=?8",
        ))?;
        for event in facts {
            if event.subject.event_name() != "changed" {
                continue;
            }
            let body: Option<String> = db(detail
                .query_row(
                    params![
                        event.id,
                        event.subject.as_str(),
                        event.event_rev.get(),
                        origin,
                        caller.as_str(),
                        binding.as_slice(),
                        access_generation.as_slice(),
                        writer_epoch
                    ],
                    |r| r.get(0),
                )
                .optional())?;
            event.data = body
                .map(|body| crate::decode(&body).map(aw_control::events::EventData::FileChange))
                .transpose()?;
        }
        Ok(())
    }
}

/// Explicit observation of the issuing Agent's own standing filesystem source.
/// Only the exact Job's changed selector may bypass the ordinary self-event exclusion.
pub(crate) fn file_change_subscription_in(
    c: &Connection,
    caller: &PrincipalId,
    origin: &str,
    source: &str,
    subject: &str,
    selector: &str,
) -> Result<bool> {
    if subject != selector || !subject.ends_with(".e:changed") || !source.contains("/j:src_") {
        return Ok(false);
    }
    db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM durable_source_jobs
       WHERE job_ref=?1 AND origin_ref=?2 AND created_by=?3 AND start_checkpoint IS NOT NULL)",
        params![source, origin, caller.as_str()],
        |r| r.get(0),
    ))
}
