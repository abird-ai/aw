//! Stable database encoding. Registration fingerprints include these exact bytes.
use crate::{Result, SourceCondition};
use aw_control::{
    sources::{FileChanges, FileWatch},
    DecimalU64,
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum StoredCondition {
    ClockAt { unix_ms: DecimalU64 },
    File(FileWatch),
    Changes(FileChanges),
}

pub(super) fn encode(condition: &SourceCondition) -> Result<String> {
    crate::json(&match condition {
        SourceCondition::Alarm { at } => StoredCondition::ClockAt {
            unix_ms: DecimalU64::new(*at),
        },
        SourceCondition::File(watch) => StoredCondition::File(watch.clone()),
        SourceCondition::Changes(watch) => StoredCondition::Changes(watch.clone()),
    })
}

pub(super) fn decode(encoded: &str) -> Result<SourceCondition> {
    Ok(match crate::decode(encoded)? {
        StoredCondition::ClockAt { unix_ms } => SourceCondition::Alarm { at: unix_ms.get() },
        StoredCondition::File(watch) => SourceCondition::File(watch),
        StoredCondition::Changes(watch) => SourceCondition::Changes(watch),
    })
}
