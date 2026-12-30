//! Read-only account evidence, independent of inference and settlement.
use crate::{
    config::{destination_fingerprint, Profile},
    metering::parse_pico,
};
use serde::Deserialize;
use serde_json::value::RawValue;

const DEEPSEEK: &str = "https://api.deepseek.com/user/balance";
const OPENROUTER: &str = "https://openrouter.ai/api/v1/credits";
const MAX_BODY: usize = 4096;
const MAX_UNIX_US: i64 = 253_402_300_799_999_999; // End of year 9999 UTC.
const FRESH_US: i64 = 60_000_000;

/// The authorized owner supplies a complete, uncached, direct HTTPS reply.
/// Use the actual method and URL, without redirects or URL rewriting.
#[derive(Clone, Copy)]
pub struct FundingReply<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub status: u16,
    pub body: &'a [u8],
    /// Owner receipt time in Unix microseconds, not a provider timestamp.
    pub observed_at_us: i64,
}

enum Ledger {
    DeepSeekUsd,
    DeepSeekCny,
    OpenRouter { usage: u64 },
}

/// Neither a charge nor evidence of dispatch, available quota, affordability
/// or permission to retry. No response body or credential is retained.
pub struct FundingObservation {
    destination: String,
    observed_at_us: i64,
    ledger: Ledger,
    funded: bool,
}

impl FundingObservation {
    /// The configured destination and auth reference, not proof of account identity.
    pub fn destination_fingerprint(&self) -> &str {
        &self.destination
    }

    pub fn observed_at_us(&self) -> i64 {
        self.observed_at_us
    }

    pub fn is_depleted(&self) -> bool {
        !self.funded
    }

    /// Owner receipt within the last minute, never a future reading.
    pub fn is_fresh_at(&self, now_us: i64) -> bool {
        (self.observed_at_us..=MAX_UNIX_US).contains(&now_us)
            && now_us - self.observed_at_us <= FRESH_US
    }

    /// A depleted baseline followed by a positive reading at most one minute
    /// old. The owner must bind both reads to the same authorized account
    /// and exact pause; the baseline must not predate it. A matching key
    /// reference cannot prove account continuity. `now_us` is Unix µs.
    pub fn replenished_by(&self, after: &Self, now_us: i64) -> bool {
        self.is_depleted()
            && after.funded
            && self.observed_at_us < after.observed_at_us
            && after.is_fresh_at(now_us)
            && self.destination == after.destination
            && match (&self.ledger, &after.ledger) {
                (Ledger::DeepSeekUsd, Ledger::DeepSeekUsd)
                | (Ledger::DeepSeekCny, Ledger::DeepSeekCny) => true,
                // Crossing zero with nondecreasing cumulative usage implies
                // credits increased. A usage rollback alone isn't a top-up.
                (Ledger::OpenRouter { usage: a }, Ledger::OpenRouter { usage: b }) => b >= a,
                _ => false,
            }
    }
}

impl Profile {
    /// Exact supported read-only GET destination. No authority, key lookup or I/O.
    pub fn funding_endpoint(&self) -> Option<&'static str> {
        let preset = self.preset()?;
        if self.base_url != preset.base_url
            || self.ca_file.is_some()
            || self.oauth_connector.is_some()
        {
            return None;
        }
        let url = match preset.name {
            "deepseek" => DEEPSEEK,
            "openrouter" | "openrouter-responses" => OPENROUTER,
            _ => return None,
        };
        self.validate().ok()?;
        Some(url)
    }

    /// Decode up to 4 KiB from a stock DeepSeek balance (one USD or CNY
    /// ledger) or OpenRouter credits GET. No key resolution or I/O.
    /// `None` is unknown, never zero. A single reading is not replenishment.
    pub fn funding_observation(&self, reply: FundingReply<'_>) -> Option<FundingObservation> {
        if reply.method != "GET"
            || reply.status != 200
            || reply.body.len() > MAX_BODY
            || !(1..=MAX_UNIX_US).contains(&reply.observed_at_us)
            || reply.url != self.funding_endpoint()?
        {
            return None;
        }
        let (ledger, funded) = match reply.url {
            DEEPSEEK => deepseek(reply.body)?,
            OPENROUTER => openrouter(reply.body)?,
            _ => return None,
        };
        Some(FundingObservation {
            destination: destination_fingerprint(self).ok()?,
            observed_at_us: reply.observed_at_us,
            ledger,
            funded,
        })
    }
}

// Derived structs also accept positional arrays. Require named fields at
// each level and keep the original numeric lexemes, never rounded JSON floats.
fn object<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Option<T> {
    if !body.trim_ascii_start().starts_with(b"{") {
        return None;
    }
    serde_json::from_slice(body).ok()
}

fn amount(raw: &str) -> Option<u64> {
    if raw.contains(['e', 'E']) || (raw.starts_with('0') && raw != "0" && !raw.starts_with("0.")) {
        return None;
    }
    parse_pico(raw)
}

fn deepseek(body: &[u8]) -> Option<(Ledger, bool)> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Balance<'a> {
        is_available: bool,
        // One unambiguous currency; never combine balances or convert units.
        #[serde(borrow)]
        balance_infos: [&'a RawValue; 1],
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Info<'a> {
        currency: &'a str,
        total_balance: &'a str,
        granted_balance: &'a str,
        topped_up_balance: &'a str,
    }
    let balance: Balance<'_> = object(body)?;
    let info: Info<'_> = object(balance.balance_infos[0].get().as_bytes())?;
    let ledger = match info.currency {
        "USD" => Ledger::DeepSeekUsd,
        "CNY" => Ledger::DeepSeekCny,
        _ => return None,
    };
    let total = amount(info.total_balance)?;
    let sum = amount(info.granted_balance)?.checked_add(amount(info.topped_up_balance)?)?;
    (sum == total && balance.is_available == (total > 0)).then_some((ledger, balance.is_available))
}

fn openrouter(body: &[u8]) -> Option<(Ledger, bool)> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Reply<'a> {
        #[serde(borrow)]
        data: &'a RawValue,
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Credits<'a> {
        #[serde(borrow)]
        total_credits: &'a RawValue,
        #[serde(borrow)]
        total_usage: &'a RawValue,
    }
    let reply: Reply<'_> = object(body)?;
    let data: Credits<'_> = object(reply.data.get().as_bytes())?;
    let credits = amount(data.total_credits.get())?;
    let usage = amount(data.total_usage.get())?;
    Some((Ledger::OpenRouter { usage }, credits > usage))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Preset;

    const NOW: i64 = 1_800_000_000_000_000;
    const CREDITS: &[u8] = br#"{"data":{"total_credits":10.000000000001,"total_usage":10}}"#;

    fn reply<'a>(url: &'a str, body: &'a [u8], observed_at_us: i64) -> FundingReply<'a> {
        FundingReply {
            method: "GET",
            url,
            status: 200,
            body,
            observed_at_us,
        }
    }

    #[test]
    fn exact_get_only() {
        let mut profile = Preset::named("openrouter-responses").unwrap().profile();
        assert_eq!(profile.funding_endpoint(), Some(OPENROUTER));
        let ok = reply(OPENROUTER, CREDITS, NOW);
        assert!(profile.funding_observation(ok).is_some());
        let mut large = CREDITS.to_vec();
        large.resize(MAX_BODY + 1, b' ');
        for bad in [
            FundingReply {
                method: "POST",
                ..ok
            },
            FundingReply { status: 202, ..ok },
            reply("https://openrouter.ai.example/api/v1/credits", CREDITS, NOW),
            reply("https://openrouter.ai/api/v1/credits?x", CREDITS, NOW),
            reply(DEEPSEEK, CREDITS, NOW),
            reply(OPENROUTER, &large, NOW),
            reply(OPENROUTER, CREDITS, 0),
            reply(OPENROUTER, CREDITS, i64::MAX),
        ] {
            assert!(profile.funding_observation(bad).is_none());
        }
        profile.base_url = "https://openrouter.ai.example/api/v1".into();
        assert!(profile.funding_endpoint().is_none());
        assert!(profile.funding_observation(ok).is_none());
    }

    #[test]
    fn credits_must_cross_zero_without_rounding_or_usage_rollback() {
        let mut profile = Preset::named("openrouter").unwrap().profile();
        let read = |body: &[u8], at| profile.funding_observation(reply(OPENROUTER, body, at));
        let empty = br#"{"data":{"total_credits":10,"total_usage":10}}"#;
        let before = read(empty, NOW - 1).unwrap();
        let after = read(CREDITS, NOW).unwrap();
        assert!(before.replenished_by(&after, NOW));
        assert!(!before.replenished_by(&after, NOW - 1));
        assert!(!before.replenished_by(&after, NOW + FRESH_US + 1));
        assert!(!read(empty, NOW).unwrap().replenished_by(&after, NOW));
        assert!(!read(CREDITS, NOW - 1).unwrap().replenished_by(&after, NOW));
        let rollback = br#"{"data":{"total_credits":10,"total_usage":9}}"#;
        assert!(!before.replenished_by(&read(rollback, NOW).unwrap(), NOW));
        for bad in [
            "{}",
            r#"{"data":[11,10]}"#,
            r#"{"data":{"total_credits":11,"total_usage":10,"total_usage":0}}"#,
            r#"{"data":{"total_credits":11,"total_usage":10.0000000000000001}}"#,
            r#"{"data":{"total_credits":"11","total_usage":10}}"#,
            r#"{"data":{"total_credits":11,"total_usage":-1}}"#,
        ] {
            assert!(read(bad.as_bytes(), NOW).is_none());
        }
        profile.api_key_env = None;
        let other = profile.funding_observation(reply(OPENROUTER, CREDITS, NOW));
        assert!(!before.replenished_by(&other.unwrap(), NOW));
    }

    #[test]
    fn availability_requires_a_consistent_balance_in_the_same_currency() {
        let profile = Preset::named("deepseek").unwrap().profile();
        let read =
            |body: &str, at| profile.funding_observation(reply(DEEPSEEK, body.as_bytes(), at));
        let empty = r#"{"is_available":false,"balance_infos":[{"currency":"CNY",
            "total_balance":"0.00","granted_balance":"0","topped_up_balance":"0.00"}]}"#;
        let paid = r#"{"is_available":true,"balance_infos":[{"currency":"CNY",
            "total_balance":"0.30","granted_balance":"0.10","topped_up_balance":"0.20"}]}"#;
        let before = read(empty, NOW - 1).unwrap();
        assert!(before.replenished_by(&read(paid, NOW).unwrap(), NOW));
        let usd = read(&paid.replace("CNY", "USD"), NOW).unwrap();
        assert!(!before.replenished_by(&usd, NOW));
        assert!(read(&paid.replace("true", "false"), NOW).is_none());
        assert!(read(&paid.replace("0.30", "0.31"), NOW).is_none());
        assert!(read(r#"{"is_available":true}"#, NOW).is_none());
    }
}
