//! Provider clocks are timing evidence only. Resolve relative waits once,
//! at response headers, before reading any error body.
use crate::config::{Profile, ProviderKind};
use aw_agent_core::retry::reset_at_rfc3339;
use reqwest::header::{HeaderMap, RETRY_AFTER};
use std::time::{Duration, SystemTime};

fn single<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let raw = values.next()?;
    if raw.as_bytes().len() > 64 || values.next().is_some() {
        return None;
    }
    let value = raw.to_str().ok()?.trim();
    (!value.is_empty()).then_some(value)
}

fn retry_after(headers: &HeaderMap, now: SystemTime) -> Option<SystemTime> {
    let value = single(headers, RETRY_AFTER.as_str())?;
    if value.bytes().all(|c| c.is_ascii_digit()) {
        now.checked_add(Duration::from_secs(value.parse().ok()?))
    } else {
        httpdate::parse_http_date(value)
            .ok()
            .filter(|at| *at >= now)
    }
}

// OpenAI reset durations, e.g. 6m0s, 1.25s or 500ms. Require units in
// descending order and consume the entire field. No floating point or
// guessing whether a bare number means seconds, milliseconds or an epoch.
fn openai_delay(mut value: &str) -> Option<Duration> {
    let mut total = Duration::ZERO;
    let mut previous = u64::MAX;
    loop {
        let end = value.find(|c: char| !c.is_ascii_digit())?;
        let (digits, suffix) = value.split_at(end);
        let count = digits.parse::<u64>().ok()?;
        if let Some(fraction) = suffix.strip_prefix('.') {
            let digits = fraction.strip_suffix('s')?;
            if previous <= 1000 || digits.len() > 9 || !digits.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let nanos = digits.parse::<u32>().ok()? * 10u32.pow(9 - digits.len() as u32);
            return total.checked_add(Duration::new(count, nanos));
        }
        let (unit, millis) = [
            ("d", 86_400_000),
            ("h", 3_600_000),
            ("ms", 1),
            ("m", 60_000),
            ("s", 1000),
        ]
        .into_iter()
        .find(|(unit, _)| suffix.starts_with(*unit))?;
        if millis >= previous {
            return None;
        }
        previous = millis;
        total = total.checked_add(Duration::from_millis(count.checked_mul(millis)?))?;
        value = &suffix[unit.len()..];
        if value.is_empty() {
            return Some(total);
        }
    }
}

// Azure has a resource-specific origin rather than a fixed preset.
fn azure_resource(profile: &Profile) -> bool {
    profile.kind == ProviderKind::Azure
        && profile.endpoint().is_ok_and(|url| {
            url.scheme() == "https"
                && url.port().is_none()
                && url
                    .host_str()
                    .and_then(|host| host.strip_suffix(".openai.azure.com"))
                    .is_some_and(|resource| !resource.is_empty() && !resource.contains('.'))
        })
}

pub(super) fn not_before(
    profile: &Profile,
    status: u16,
    headers: &HeaderMap,
    now: SystemTime,
) -> Option<SystemTime> {
    let standard = retry_after(headers, now);
    if status != 429 {
        return standard;
    }
    // Preset identity binds the API and exact destination, not an account
    // name or a portable request dialect. Keep independent valid floors.
    let reset = match profile.preset().map(|p| p.name) {
        Some("openai" | "openai-responses") => {
            ["x-ratelimit-reset-requests", "x-ratelimit-reset-tokens"]
                .into_iter()
                .filter_map(|key| now.checked_add(openai_delay(single(headers, key)?)?))
                .max()
        }
        Some("anthropic") => [
            "anthropic-ratelimit-requests-reset",
            "anthropic-ratelimit-tokens-reset",
            "anthropic-ratelimit-input-tokens-reset",
            "anthropic-ratelimit-output-tokens-reset",
        ]
        .into_iter()
        .filter_map(|key| reset_at_rfc3339(single(headers, key)?))
        .filter(|at| *at >= now)
        .max(),
        _ if azure_resource(profile) => single(headers, "retry-after-ms")
            .filter(|s| s.bytes().all(|c| c.is_ascii_digit()))
            .and_then(|s| now.checked_add(Duration::from_millis(s.parse().ok()?))),
        _ => None,
    };
    standard.max(reset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Preset;
    use std::time::UNIX_EPOCH;

    #[test]
    fn retry_after_accepts_http_dates_or_seconds_but_not_ambiguous_hints() {
        let mut headers = HeaderMap::new();
        let now = UNIX_EPOCH;
        let due = now + Duration::from_secs(1800);
        for value in ["1800".to_owned(), httpdate::fmt_http_date(due)] {
            headers.insert(RETRY_AFTER, value.parse().unwrap());
            assert_eq!(retry_after(&headers, now), Some(due));
        }
        headers.append(RETRY_AFTER, "2".parse().unwrap());
        assert_eq!(retry_after(&headers, now), None);
        for value in ["-1", "18446744073709551616", "secret"] {
            headers.insert(RETRY_AFTER, value.parse().unwrap());
            assert_eq!(retry_after(&headers, now), None);
        }
    }

    #[test]
    fn longest_valid_reset_is_specific_to_the_destination() {
        let now = UNIX_EPOCH;
        let mut headers = HeaderMap::new();
        headers.insert(RETRY_AFTER, "2".parse().unwrap());
        headers.insert("x-ratelimit-reset-requests", "5500ms".parse().unwrap());
        headers.insert("x-ratelimit-reset-tokens", "1m2.125s".parse().unwrap());
        headers.insert("retry-after-ms", "4901".parse().unwrap());
        headers.insert(
            "anthropic-ratelimit-input-tokens-reset",
            "1970-01-01T01:01:30.000001+01:00".parse().unwrap(),
        );
        let due = |profile: &Profile| not_before(profile, 429, &headers, now).unwrap();
        let mut openai = Preset::named("openai-responses").unwrap().profile();
        assert_eq!(due(&openai), now + Duration::from_millis(62_125));
        openai.base_url = "https://api.openai.com.example/v1".into();
        assert_eq!(due(&openai), now + Duration::from_secs(2));
        let anthropic = Preset::named("anthropic").unwrap().profile();
        assert_eq!(due(&anthropic), now + Duration::from_micros(90_000_001));
        let azure = Profile::for_endpoint(ProviderKind::Azure, "https://a.openai.azure.com");
        assert_eq!(due(&azure), now + Duration::from_millis(4901));

        let profile = Preset::named("openai").unwrap().profile();
        headers.remove(RETRY_AFTER);
        assert_eq!(not_before(&openai, 429, &headers, now), None);
        assert_eq!(not_before(&profile, 503, &headers, now), None);
        headers.append("x-ratelimit-reset-tokens", "3m".parse().unwrap());
        assert_eq!(
            not_before(&profile, 429, &headers, now),
            Some(now + Duration::from_millis(5500))
        );
        headers.insert(RETRY_AFTER, "600".parse().unwrap());
        assert_eq!(
            not_before(&profile, 429, &headers, now),
            Some(now + Duration::from_secs(600))
        );
        for value in [
            "900",
            "1s2s",
            "1m1h",
            "2s junk",
            "1e2s",
            "18446744073709551615h",
        ] {
            assert_eq!(openai_delay(value), None);
        }
    }
}
