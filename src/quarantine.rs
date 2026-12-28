use aw::{Error, PrincipalId, Result};
use std::path::PathBuf;

#[derive(Debug, clap::Args)]
pub(super) struct Inspect {
    /// Complete private operator archive, not a SQLite backup.
    #[arg(long = "state-archive", value_name = "DIR")]
    archive: PathBuf,
    /// Matching offline restore with both quarantine markers intact.
    #[arg(long = "state-restored", value_name = "DIR")]
    restored: PathBuf,
}

impl Inspect {
    pub(super) fn run(self) -> Result<u8> {
        let owner = PrincipalId::new(aw_platform::local_principal()?)?;
        let review = aw_store::inspect_quarantined_restore(&self.archive, &self.restored, &owner)
            .map_err(|_| {
            Error::Denied(
                "cannot verify private archive, quarantine and original Session ownership",
            )
        })?;

        super::print_json(&serde_json::json!({
            "status": "quarantined",
            "activation_authorized": false,
            "risks": review.risks,
            "recorded_effect_requests": review.recorded_effect_requests,
            "notice": concat!(
                "Original risk counts can overlap. Review requests for this copy and generation ",
                "settle nothing. Even zero counts do not authorize activation or replay."
            )
        }))?;
        Ok(0)
    }
}
