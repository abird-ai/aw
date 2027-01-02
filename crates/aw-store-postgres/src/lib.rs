//! Native, tenant-scoped operations on explicitly provisioned application projections.
//! No DDL, role change, automatic connection, retry or credential discovery.
use aw_agent_core::{Error, Result};
use aw_store_api::admission::{AdmissionStatus, Intent, Namespace};
pub use deadpool_postgres::{tokio_postgres as driver, Manager, Pool};
use std::{future::Future, sync::Arc, time::Duration};
pub use tokio_postgres::{Config, Transaction};

mod sessions;
pub use sessions::Sessions;

const WAIT: Duration = Duration::from_secs(5);

async fn bounded<T>(f: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(WAIT, f).await.map_err(|_| {
        Error::Unavailable("PostgreSQL wait expired; inspect original operation before retry")
    })?
}

fn database(_: tokio_postgres::Error) -> Error {
    Error::Storage("PostgreSQL operation failed; roll back or reconcile original operation")
}

struct Binding {
    pool: Pool,
    schema: String,
    namespace: Namespace,
    status: String,
    admit: String,
}

#[derive(Clone)]
pub struct Postgres(Arc<Binding>);

pub struct Builder {
    pool: Pool,
    schema: String,
    namespace: Namespace,
}

impl Builder {
    pub fn schema(mut self, schema: &str) -> Self {
        self.schema = schema.to_owned();
        self
    }

    pub async fn open(self) -> Result<Postgres> {
        let Self {
            pool,
            schema,
            namespace,
        } = self;
        if schema.is_empty()
            || schema.len() > 63
            || !schema.as_bytes()[0].is_ascii_lowercase()
            || schema.starts_with("pg_")
            || schema == "information_schema"
            || !schema
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(Error::Denied("invalid PostgreSQL application schema"));
        }
        let schema = format!("\"{schema}\"");
        let predicate = "i.store_id=$1 AND i.tenant=$2 AND i.principal=$3 AND i.generation=$4
            AND i.operation=$5 AND i.reservation=$6 AND i.session_id=$7 AND i.branch_id=$8
            AND i.turn_id=$9 AND i.ordinal=$10 AND i.request=$11 AND i.intent=$12";
        let fence = format!(
            "SELECT 1 FROM {schema}.aw_writers
            WHERE store_id=$1 AND tenant=$2 AND principal=$3 AND generation=$4 AND enabled
            FOR SHARE"
        );
        let status = format!(
            "SELECT i.admitted FROM {schema}.aw_invocations i WHERE {predicate}
            AND EXISTS ({fence}) LIMIT 2"
        );
        let admit = format!(
            "UPDATE {schema}.aw_invocations i SET admitted=true
            WHERE {predicate} AND NOT i.admitted AND EXISTS ({fence})"
        );
        let store = Postgres(Arc::new(Binding {
            pool,
            schema,
            namespace,
            status,
            admit,
        }));
        bounded(async {
            let client=store.0.pool.get().await.map_err(|_|Error::Unavailable("PostgreSQL pool unavailable"))?;
            let b=&store.0;
            client.query_one(&format!("SELECT 1 FROM {}.aw_writers WHERE store_id=$1 AND tenant=$2
                AND NOT pg_catalog.pg_is_in_recovery() AND pg_catalog.current_setting('transaction_read_only')='off' LIMIT 1",b.schema),
                &[&b.namespace.store(),&b.namespace.tenant()]).await.map_err(database)?;
            client.prepare(&b.admit).await.map_err(database)?;
            client.prepare(&b.status).await.map_err(database)?;
            Ok(())
        }).await?;
        Ok(store)
    }
}

impl Postgres {
    pub fn from_pool(pool: Pool, namespace: Namespace) -> Builder {
        Builder {
            pool,
            namespace,
            schema: "aw".to_owned(),
        }
    }

    /// Only an explicitly named absolute local socket uses the bundled NoTls
    /// connector. For remote deployments supply an authenticated TLS pool.
    #[cfg(unix)]
    pub async fn connect(config: Config, namespace: Namespace) -> Result<Self> {
        if !matches!(config.get_hosts(),[tokio_postgres::config::Host::Unix(path)] if path.is_absolute())
            || !config.get_hostaddrs().is_empty()
            || config.get_dbname().is_none()
            || config.get_user().is_none()
        {
            return Err(Error::Denied("explicit socket, database and user required"));
        }
        let manager = deadpool_postgres::Manager::new(config, tokio_postgres::NoTls);
        let pool = Pool::builder(manager)
            .max_size(8)
            .build()
            .map_err(|_| Error::Config("invalid PostgreSQL pool".into()))?;
        Self::from_pool(pool, namespace).open().await
    }

    pub fn in_transaction<'a, 'c>(&'a self, tx: &'a mut Transaction<'c>) -> Invocations<'a, 'c> {
        Invocations {
            binding: &self.0,
            tx,
        }
    }

    pub async fn status(&self, i: &Intent, reservation: &str) -> Result<AdmissionStatus> {
        i.check_reservation(&self.0.namespace, reservation)?;
        bounded(async {
            let mut client = self
                .0
                .pool
                .get()
                .await
                .map_err(|_| Error::Unavailable("PostgreSQL pool unavailable"))?;
            let mut tx = client.transaction().await.map_err(database)?;
            let result = self.in_transaction(&mut tx).status(i, reservation).await?;
            tx.commit().await.map_err(database)?;
            Ok(result)
        })
        .await
    }
}

pub struct Invocations<'a, 'c> {
    binding: &'a Binding,
    tx: &'a mut Transaction<'c>,
}

impl Invocations<'_, '_> {
    /// Provisional. On error or abandonment the owner must roll back. Only
    /// the outermost confirmed commit may release a dispatch acknowledgement.
    pub async fn admit(&mut self, i: &Intent, reservation: &str) -> Result<()> {
        self.operation(i, reservation, true).await.map(drop)
    }
    pub async fn status(&mut self, i: &Intent, reservation: &str) -> Result<AdmissionStatus> {
        self.operation(i, reservation, false).await
    }

    async fn operation(
        &mut self,
        i: &Intent,
        reservation: &str,
        write: bool,
    ) -> Result<AdmissionStatus> {
        let b = self.binding;
        i.check_reservation(&b.namespace, reservation)?;
        bounded(async {
            let args: &[&(dyn tokio_postgres::types::ToSql + Sync)] = &[
                &b.namespace.store(),
                &b.namespace.tenant(),
                &i.writer().principal().as_str(),
                &i.writer().generation(),
                &i.operation(),
                &reservation,
                &i.scope().session_id,
                &i.scope().branch_id,
                &i.turn(),
                &i.ordinal(),
                &i.request(),
                &i.entry(),
            ];
            if write {
                if self
                    .tx
                    .execute(b.admit.as_str(), args)
                    .await
                    .map_err(database)?
                    != 1
                {
                    return Err(Error::Conflict("writer changed or reservation unavailable"));
                }
                return Ok(AdmissionStatus::Admitted);
            }
            let row = self
                .tx
                .query_opt(b.status.as_str(), args)
                .await
                .map_err(database)?
                .ok_or(Error::Denied(
                    "writer or original reservation does not match",
                ))?;
            Ok(if row.try_get(0).map_err(database)? {
                AdmissionStatus::Admitted
            } else {
                AdmissionStatus::Reserved
            })
        })
        .await
    }
}
