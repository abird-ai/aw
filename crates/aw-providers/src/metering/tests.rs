use super::*;
use crate::catalog::{PriceOrigin, RateUnit::*, ReportedRate, ReportedTariff};

#[test]
fn only_conflicting_winning_prompt_bands_block_a_quote() {
    let band = |threshold, rate: &str| crate::catalog::RateRule {
        min_prompt_tokens: Some(threshold),
        per_unit: [(InputToken, ReportedRate::Usd(rate.into()))].into(),
        ..Default::default()
    };
    let mut tariff = ReportedTariff {
        conditional: true,
        rules: vec![
            band(4, "0.000001"),
            band(4, "0.000002"),
            band(10, "0.000003"),
        ],
        ..Default::default()
    };
    let price = |card: &ReportedTariff, n| {
        card.estimate(
            &Breakdown::from_disjoint_tokens(n, 0, 0, 0, 0, 0).unwrap(),
            None,
        )
    };
    // At the exclusive boundary the lower conflict matters. Above it, order cannot matter.
    assert!(price(&tariff, 10).gaps.contains(&Gap::UnresolvedRule));
    assert_eq!(price(&tariff, 11).estimated_micro_usd(), Some(33));
    tariff.rules.reverse();
    assert_eq!(price(&tariff, 11).estimated_micro_usd(), Some(33));
    for rate in ["0.000003", "3e-6"] {
        let mut tied = tariff.clone();
        tied.rules.push(band(10, rate));
        let agreed = price(&tied, 11);
        assert_eq!(
            agreed.total_pico_usd(),
            Some(33_000_000),
            "{rate}: {:?}",
            agreed.gaps
        );
        tied.rules.reverse();
        assert_eq!(price(&tied, 11).estimated_micro_usd(), Some(33));
    }

    // An explicit zero is not an absent unit.
    let mut peer = band(10, "3e-6");
    peer.per_unit
        .insert(OutputToken, ReportedRate::Usd("0".into()));
    tariff.rules.push(peer);
    assert!(price(&tariff, 11).gaps.contains(&Gap::UnresolvedRule));
    tariff.rules.pop();

    // Even one picoUSD matters. A later matching rule cannot erase a conflict.
    tariff.rules.push(band(10, "0.000003000001"));
    tariff.rules.push(band(10, "0.000003"));
    let conflict = price(&tariff, 11);
    assert!(conflict.gaps.contains(&Gap::UnresolvedRule));
    assert_eq!(conflict.total_pico_usd(), None);

    // Distinct unrepresentable prices do not agree just because neither parses.
    tariff.rules = vec![band(10, "1e-14"), band(10, "2e-14")];
    assert!(price(&tariff, 11).gaps.contains(&Gap::UnresolvedRule));
}

#[test]
fn utc_is_only_needed_above_the_exclusive_prompt_threshold() {
    let mut tariff = micro_quote(&[InputToken]).tariff;
    tariff.conditional = true;
    tariff.rules.push(crate::catalog::RateRule {
        min_prompt_tokens: Some(10),
        utc_start: Some(100),
        utc_end: Some(200),
        per_unit: [(InputToken, ReportedRate::Usd("0.000003".into()))].into(),
        ..Default::default()
    });
    let price = |n, at| {
        let usage = Breakdown::from_disjoint_tokens(n, 0, 0, 0, 0, 0).unwrap();
        tariff.estimate(&usage, at)
    };

    assert_eq!(price(11, Some(3_600)).total_pico_usd(), Some(33_000_000));
    assert_eq!(price(11, Some(7_200)).total_pico_usd(), Some(11_000_000));
    let unknown = price(11, None);
    assert_eq!(unknown.gaps, [Gap::UnresolvedRule].into());
    assert_eq!(unknown.total_pico_usd(), None);

    let mut missing = Breakdown::from_disjoint_tokens(0, 0, 0, 0, 0, 0).unwrap();
    missing.totals.input_tokens = None;
    assert_eq!(
        tariff.estimate(&missing, Some(7_200)).gaps,
        [Gap::MissingInput].into()
    );
    assert!(tariff
        .estimate(&missing, Some(3_600))
        .gaps
        .contains(&Gap::UnresolvedRule));

    // At equality the override cannot apply, even inside the UTC window.
    assert_eq!(price(10, Some(3_600)).total_pico_usd(), Some(10_000_000));
    let boundary = price(10, None);
    assert!(boundary.gaps.is_empty(), "{:?}", boundary.gaps);
    assert_eq!(boundary.total_pico_usd(), Some(10_000_000));
}

#[test]
fn overlaps_and_unpriced_subsets_never_become_a_full_quote() {
    let mut quote = Quote {
        model: "m".into(),
        origin: PriceOrigin::ProviderReported,
        observed_at: Some(0),
        tariff: ReportedTariff::default(),
    };
    for (unit, usd) in [
        (InputToken, "0.000001"),
        (OutputToken, "0.000001"),
        (CacheReadToken, "0"),
        (AudioInputToken, "0.000002"),
        (CachedAudioInputToken, "0.000003"),
    ] {
        quote
            .tariff
            .per_unit
            .insert(unit, ReportedRate::Usd(usd.into()));
    }
    let mut usage = Breakdown::from_disjoint_tokens(10, 2, 4, 0, 0, 1).unwrap();
    usage.audio_input = Some(5);
    let price = |usage: &Breakdown| estimate(Some(&quote), usage, Some(0));
    let unknown = price(&usage);
    assert!(unknown.gaps.contains(&Gap::AmbiguousOverlap));
    assert!(unknown.subtotal_pico_usd.is_none());
    usage.cached_audio = Some(2);
    let partial = price(&usage);
    assert_eq!(partial.lines[&InputToken].quantity, 7);
    assert_eq!(partial.lines[&CacheReadToken].quantity, 2);
    assert_eq!(partial.lines[&AudioInputToken].quantity, 3);
    assert_eq!(partial.lines[&CachedAudioInputToken].quantity, 2);
    let mut missing = usage.clone();
    missing.audio_input = None;
    let incomplete = price(&missing);
    assert!(incomplete
        .gaps
        .contains(&Gap::MissingDetail(AudioInputToken)));
    assert!(!incomplete.gaps.contains(&Gap::InconsistentCounters));
    assert_eq!(incomplete.lines[&CachedAudioInputToken].quantity, 2);
    missing.audio_input = Some(0);
    assert!(price(&missing).gaps.contains(&Gap::InconsistentCounters));
    assert!(partial.gaps.contains(&Gap::MissingRate(ReasoningToken)));
    assert_eq!(partial.subtotal_pico_usd, Some(21_000_000));
    assert_eq!(partial.estimated_micro_usd(), None);
    usage.reasoning = Some(4);
    assert!(price(&usage).gaps.contains(&Gap::InconsistentCounters));

    // Five reads and five audio tokens fit in seven prompt tokens if they overlap.
    let mut overlap = Breakdown::from_disjoint_tokens(2, 2, 5, 0, 0, 0).unwrap();
    overlap.audio_input = Some(5);
    let ambiguous = price(&overlap);
    assert!(ambiguous.gaps.contains(&Gap::AmbiguousOverlap));
    assert!(!ambiguous.gaps.contains(&Gap::InconsistentCounters));
    overlap.cached_audio = Some(2);
    overlap.image_tokens = Some(1); // Another ambiguity can't hide the known audio overrun.
    assert!(price(&overlap).gaps.contains(&Gap::InconsistentCounters));
    overlap.image_tokens = Some(0);
    overlap.cached_audio = Some(3);
    assert_eq!(price(&overlap).estimated_micro_usd(), Some(15));

    // Three uncached audio tokens must fit in misses even without a read count.
    overlap.cached_audio = Some(2);
    overlap.cache_read = None;
    overlap.cache_misses = Some(2);
    let overrun = price(&overlap);
    assert!(
        overrun.gaps.contains(&Gap::InconsistentCounters),
        "{overrun:?}"
    );
    assert_eq!(overrun.subtotal_pico_usd, None);
    overlap.cache_misses = Some(3);
    let exact = price(&overlap);
    assert_eq!(exact.gaps, [Gap::MissingDetail(CacheReadToken)].into());
    assert!(!exact.lines.contains_key(&CacheReadToken));
    assert!(!exact.lines.contains_key(&InputToken));
    assert_eq!(exact.subtotal_pico_usd, Some(14_000_000));

    let mut unknown_cache = Breakdown::from_disjoint_tokens(10, 2, 0, 0, 0, 0).unwrap();
    unknown_cache.cache_read = None;
    let partial = price(&unknown_cache);
    assert!(partial.gaps.contains(&Gap::MissingDetail(CacheReadToken)));
    assert!(!partial.lines.contains_key(&InputToken));
    assert_eq!(partial.subtotal_pico_usd, Some(2_000_000));
}

#[test]
fn exhaustive_cache_details_separate_media_from_reads() {
    let card = micro_quote(&[
        InputToken,
        OutputToken,
        CacheReadToken,
        AudioInputToken,
        CachedAudioInputToken,
        ImageToken,
    ])
    .tariff;
    let mut usage = Breakdown::from_disjoint_tokens(4, 2, 3, 0, 0, 0).unwrap();
    usage.input_images = Some(1);
    usage.image_tokens = Some(1);
    usage.audio_input = Some(2);
    usage.cached_text = Some(2);
    let price = |usage: &Breakdown| card.estimate(usage, None);
    assert_eq!(price(&usage).gaps, [Gap::AmbiguousOverlap].into());

    // All three reads are text. Don't invent a cached-audio count.
    usage.cached_text = Some(3);
    let full = price(&usage);
    assert_eq!(full.estimated_micro_usd(), Some(9));
    assert_eq!(full.lines[&InputToken].quantity, 1);
    assert_eq!(full.lines[&AudioInputToken].quantity, 2);
    assert!(!full.lines.contains_key(&CachedAudioInputToken));

    usage.cached_text = Some(2);
    usage.cached_audio = Some(1);
    let mixed = price(&usage);
    assert_eq!(mixed.estimated_micro_usd(), Some(9));
    assert_eq!(mixed.lines[&CacheReadToken].quantity, 2);
    assert_eq!(mixed.lines[&CachedAudioInputToken].quantity, 1);
    assert_eq!(mixed.lines[&AudioInputToken].quantity, 1);

    usage.cache_write = Some(1);
    assert!(price(&usage).gaps.contains(&Gap::AmbiguousOverlap));
}

#[test]
fn missing_cache_reads_do_not_make_prompt_audio_uncached() {
    let tariff = micro_quote(&[
        InputToken,
        OutputToken,
        CacheReadToken,
        AudioInputToken,
        Request,
        WebSearch,
    ])
    .tariff;
    let mut usage = Breakdown::from_disjoint_tokens(7, 2, 0, 0, 0, 0).unwrap();
    usage.audio_input = Some(5);
    usage.web_searches = Some(1);
    assert_eq!(
        tariff.estimate(&usage, None).estimated_micro_usd(),
        Some(11)
    );

    usage.cache_read = None;
    let partial = tariff.estimate(&usage, None);
    assert_eq!(partial.gaps, [Gap::MissingDetail(CacheReadToken)].into());
    assert!(!partial.lines.contains_key(&AudioInputToken));
    assert_eq!(partial.subtotal_pico_usd, Some(4_000_000)); // request, search, output

    // All misses rule out cached audio without supplying a read count.
    usage.cache_misses = Some(7);
    let misses = tariff.estimate(&usage, None);
    assert_eq!(misses.gaps, partial.gaps);
    assert_eq!(misses.lines[&AudioInputToken].quantity, 5);
    assert_eq!(misses.subtotal_pico_usd, Some(9_000_000));
}

#[test]
fn omitted_audio_detail_differs_from_zero_on_a_text_card() {
    let mut tariff = ReportedTariff::default();
    for unit in [InputToken, OutputToken] {
        tariff
            .per_unit
            .insert(unit, ReportedRate::Usd("0.000001".into()));
    }
    let mut usage = Breakdown::from_disjoint_tokens(10, 2, 0, 0, 0, 0).unwrap();
    usage.sent_audio = true;
    usage.audio_input = None;
    let partial = tariff.estimate(&usage, None);
    assert!(partial.gaps.contains(&Gap::MissingDetail(AudioInputToken)));
    assert_eq!(partial.subtotal_pico_usd, Some(2_000_000));

    // Subtracting all cached tokens does not prove that no audio was cached.
    let mut cached = usage.clone();
    cached.cache_read = Some(10);
    tariff
        .per_unit
        .insert(CacheReadToken, ReportedRate::Usd("0".into()));
    let unknown = tariff.estimate(&cached, None);
    assert!(unknown.gaps.contains(&Gap::AmbiguousOverlap));
    assert_eq!(unknown.total_pico_usd(), None);

    usage.audio_input = Some(0);
    assert_eq!(
        tariff.estimate(&usage, None).estimated_micro_usd(),
        Some(12)
    );
    usage.audio_input = Some(3);
    let partial = tariff.estimate(&usage, None);
    assert!(partial.gaps.contains(&Gap::MissingRate(AudioInputToken)));
    assert_eq!(partial.lines[&InputToken].quantity, 7);

    // A free read rate is not a zero read count.
    usage.cache_read = None;
    let unknown = tariff.estimate(&usage, None);
    assert_eq!(unknown.gaps, [Gap::MissingDetail(CacheReadToken)].into());
    assert!(!unknown.lines.contains_key(&AudioInputToken));
}

#[test]
fn partial_cache_evidence_prevents_a_plain_input_quote() {
    use aw_agent_core::completion::Usage;
    use serde_json::json;
    let mut tariff = ReportedTariff::default();
    for unit in [InputToken, OutputToken] {
        tariff
            .per_unit
            .insert(unit, ReportedRate::Usd("0.000001".into()));
    }
    let totals = Usage {
        input_tokens: Some(7),
        output_tokens: Some(2),
    };
    let mut gemini = Observation::default();
    gemini.gemini(
        &json!({"usageMetadata":{
            "cacheTokensDetails":[{"modality":"TEXT","tokenCount":1}]
        }}),
        &Usage::default(),
    );
    gemini.gemini(
        &json!({"usageMetadata":{
            "promptTokenCount":7, "candidatesTokenCount":2
        }}),
        &totals,
    );
    let mut chat = Observation::default();
    chat.openai(&json!({"usage":{"prompt_cache_miss_tokens":6}}), "", false);
    chat.openai(
        &json!({"usage":{"prompt_tokens":7, "completion_tokens":2}}),
        "",
        false,
    );

    let price = |obs: &mut Observation| {
        obs.check_totals(Outcome::Terminal);
        assert!(!obs.invalid_usage);
        tariff.estimate(&obs.usage, None)
    };
    for estimate in [price(&mut gemini), price(&mut chat)] {
        assert_eq!(estimate.estimated_micro_usd(), None);
        assert!(estimate.gaps.contains(&Gap::MissingDetail(CacheReadToken)));
        assert!(!estimate.lines.contains_key(&InputToken));
        assert_eq!(estimate.subtotal_pico_usd, Some(2_000_000));
    }
    // The missing parent can still arrive, or the provider can replace a count.
    gemini.gemini(
        &json!({"usageMetadata":{"cachedContentTokenCount":1}}),
        &totals,
    );
    let known = price(&mut gemini);
    assert_eq!(known.lines[&InputToken].quantity, 6);
    assert!(known.gaps.contains(&Gap::MissingRate(CacheReadToken)));
    chat.openai(
        &json!({"usage":{"prompt_cache_miss_tokens":7,"prompt_cache_hit_tokens":0}}),
        "",
        false,
    );
    assert_eq!(price(&mut chat).estimated_micro_usd(), Some(9));
}

fn micro_quote(units: &[crate::catalog::RateUnit]) -> Quote {
    let mut tariff = ReportedTariff::default();
    for &unit in units {
        tariff
            .per_unit
            .insert(unit, ReportedRate::Usd("0.000001".into()));
    }
    Quote {
        model: "m".into(),
        origin: PriceOrigin::UserOverride,
        observed_at: None,
        tariff,
    }
}

#[test]
fn gemini_cached_images_need_a_read_total_even_without_a_cache_rate() {
    use serde_json::json;

    let profile = Profile::for_endpoint(
        crate::config::ProviderKind::Gemini,
        "https://example.invalid",
    );
    let (tx, rx) = std::sync::mpsc::channel();
    let meter = Meter::new("work", move |attempt| tx.send(attempt).unwrap()).unwrap();
    let totals = aw_agent_core::completion::Usage {
        input_tokens: Some(7),
        output_tokens: Some(2),
    };
    let part = |kind: &str, n| json!({"modality":kind,"tokenCount":n});
    let price = |correction: &str| {
        let mut pending = meter.begin(&profile, "m", None, None);
        pending.report.as_mut().unwrap().quote =
            Some(micro_quote(&[InputToken, ImageToken, OutputToken, Request]));
        pending.observation().gemini(
            &json!({"usageMetadata":{
                "promptTokenCount":7, "candidatesTokenCount":2,
                "promptTokensDetails":[part("IMAGE",2)], "cacheTokensDetails":[part("IMAGE",1)]
            }}),
            &totals,
        );
        pending.observation().gemini(
            &json!({"usageMetadata":{"cacheTokensDetails":[part(correction,0)]}}),
            &totals,
        );
        pending.terminal(&totals);
        drop(pending);
        let attempt = rx.try_recv().unwrap();
        assert_eq!(attempt.observation.usage.cache_read, None);
        attempt.estimate()
    };
    assert_eq!(price("IMAGE").estimated_micro_usd(), Some(10));
    // Updating a sibling cannot resolve the overlap.
    let partial = price("VIDEO");
    assert_eq!(
        partial.gaps,
        [
            Gap::AdditionalWork,
            Gap::AmbiguousOverlap,
            Gap::MissingDetail(CacheReadToken)
        ]
        .into()
    );
    assert_eq!(partial.lines.len(), 1);
    assert_eq!(partial.lines[&Request].quantity, 1);
    assert_eq!(partial.subtotal_pico_usd, Some(1_000_000));
}

#[test]
fn gemini_modality_counts_cannot_exceed_their_parent_total() {
    use aw_agent_core::completion::Usage;
    use serde_json::json;
    let profile = Profile::for_endpoint(
        crate::config::ProviderKind::Gemini,
        "https://example.invalid",
    );
    let meter = Meter::new("work", |_| {}).unwrap();
    let mut pending = meter.begin(&profile, "m", None, None);
    let totals = Usage {
        input_tokens: Some(7),
        output_tokens: Some(5),
    };
    pending.terminal(&totals);
    let attempt = pending.report.as_mut().unwrap();
    attempt.quote = Some(micro_quote(&[
        InputToken,
        VideoInputToken,
        OutputToken,
        ReasoningToken,
    ]));
    let price = |text, candidates, cached| {
        let mut report = attempt.clone();
        let obs = &mut report.observation;
        // The details arrive first. The later video count doesn't replace text.
        obs.gemini(
            &json!({"usageMetadata":{
                "promptTokensDetails":[{"modality":"TEXT","tokenCount":text}],
                "cacheTokensDetails":[{"modality":"TEXT","tokenCount":cached}],
                "candidatesTokensDetails":[{"modality":"TEXT","tokenCount":candidates}]
            }}),
            &Usage::default(),
        );
        obs.gemini(
            &json!({"usageMetadata":{
                "promptTokenCount":7, "cachedContentTokenCount":0,
                "promptTokensDetails":[{"modality":"VIDEO","tokenCount":4}],
                "candidatesTokenCount":2, "thoughtsTokenCount":3
            }}),
            &totals,
        );
        obs.check_totals(Outcome::Terminal);
        report.estimate()
    };
    assert_eq!(price(3, 2, 0).estimated_micro_usd(), Some(12));
    // Thoughts are not part of the candidate breakdown.
    for estimate in [price(4, 2, 0), price(3, 3, 0), price(3, 2, 1)] {
        assert_eq!(estimate.estimated_micro_usd(), None);
        assert!(estimate.gaps.contains(&Gap::InconsistentCounters));
    }
}

#[test]
fn gemini_unknown_modalities_keep_numeric_bounds_for_late_totals() {
    use aw_agent_core::completion::Usage;
    use serde_json::json;
    let part = |name: &str, n: u64| json!({"modality":name,"tokenCount":n});
    // TEXT and A establish two uncached tokens. B and C are disjoint
    // even though one appears only on the cache side.
    let details = json!({"usageMetadata":{
        "promptTokensDetails":[part("TEXT",3),part("A",2),part("B",2)],
        "cacheTokensDetails":[part("TEXT",2),part("A",1),part("C",2)]
    }});
    let invalid = |input, reads, revision| {
        let mut obs = Observation::default();
        obs.gemini(&details, &Usage::default());
        obs.gemini(
            &json!({"usageMetadata":{"promptTokenCount":input,
                "cachedContentTokenCount":reads,"cacheTokensDetails":revision}}),
            &Usage {
                input_tokens: Some(input),
                ..Default::default()
            },
        );
        obs.check_totals(Outcome::Terminal);
        assert!(obs.additional_work);
        obs.invalid_usage
    };
    assert!(!invalid(9, 7, json!(null)));
    assert!(invalid(8, 5, json!(null)));
    assert!(invalid(9, 8, json!(null)));
    // A replacement from another frame cannot be matched by label.
    assert!(!invalid(8, 5, json!([part("A", 2), part("B", 1)])));
}

#[test]
fn gemini_cache_details_must_fit_the_matching_prompt_modality() {
    use serde_json::json;

    let totals = aw_agent_core::completion::Usage {
        input_tokens: Some(7),
        output_tokens: Some(2),
    };
    let invalid = |kind, prompt, cached, update| {
        let mut obs = Observation::default();
        obs.gemini(
            &json!({"usageMetadata":{
                "promptTokenCount":7, "cachedContentTokenCount":5,
                "promptTokensDetails":[{"modality":kind,"tokenCount":prompt}],
                "cacheTokensDetails":[{"modality":kind,"tokenCount":cached}]
            }}),
            &totals,
        );
        if update {
            obs.gemini(
                &json!({"usageMetadata":{
                    "cacheTokensDetails":[{"modality":kind,"tokenCount":3}]
                }}),
                &totals,
            );
        }
        obs.check_totals(Outcome::Terminal);
        obs.invalid_usage
    };
    for kind in ["TEXT", "AUDIO", "OTHER"] {
        assert!(!invalid(kind, 5, 3, false));
        assert!(invalid(kind, 5, 2, true), "{kind}: eight tokens in seven");
        assert!(invalid(kind, 3, 4, true), "{kind}: cached more than sent");
        assert!(invalid(kind, 3, 4, false));
    }

    // Cached text can't overlap audio, even without a prompt text count.
    let mut mixed = Observation::default();
    for usage in [
        json!({"promptTokenCount":7, "cachedContentTokenCount":3,
            "cacheTokensDetails":[{"modality":"TEXT","tokenCount":3}],
            "promptTokensDetails":[{"modality":"AUDIO","tokenCount":5}]}),
        json!({"promptTokensDetails":[{"modality":"AUDIO","tokenCount":4}]}),
    ] {
        mixed.gemini(&json!({"usageMetadata":usage}), &totals);
    }
    mixed.check_totals(Outcome::Terminal);
    assert!(mixed.invalid_usage);

    // A revised prompt can precede the corresponding cache correction.
    let mut split = Observation::default();
    for usage in [
        json!({"promptTokenCount":7,"cachedContentTokenCount":5,
            "cacheTokensDetails":[{"modality":"AUDIO","tokenCount":2}]}),
        json!({"promptTokensDetails":[{"modality":"AUDIO","tokenCount":5}]}),
        json!({"cacheTokensDetails":[{"modality":"AUDIO","tokenCount":3}]}),
    ] {
        split.gemini(&json!({"usageMetadata":usage}), &totals);
    }
    split.check_totals(Outcome::Terminal);
    assert!(!split.invalid_usage);
}

#[test]
fn gemini_split_updates_can_converge_without_counting_tool_work_as_output() {
    use aw_agent_core::completion::Usage;
    use serde_json::json;
    let mut obs = Observation::default();
    let initial = Usage {
        input_tokens: Some(7),
        output_tokens: Some(1),
    };
    obs.gemini(
        &json!({"usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":1,
            "totalTokenCount":8}}),
        &initial,
    );
    obs.gemini(
        &json!({"usageMetadata":{"totalTokenCount":12,
            "candidatesTokensDetails":[{"modality":"TEXT","tokenCount":2}]}}),
        &initial,
    );
    let totals = Usage {
        input_tokens: Some(7),
        output_tokens: Some(2),
    };
    obs.gemini(
        &json!({"usageMetadata":{"candidatesTokenCount":2}}),
        &totals,
    );
    let mut tool = obs.clone();
    for (kind, count) in [("TEXT", 1), ("AUDIO", 2)] {
        tool.gemini(
            &json!({"usageMetadata":{"toolUsePromptTokensDetails":[
                {"modality":kind,"tokenCount":count}
            ]}}),
            &totals,
        );
    }
    let mut partial = tool.clone();
    partial.check_totals(Outcome::Terminal);
    assert!(partial.additional_work && !partial.invalid_usage);
    let mut overrun = tool.clone();
    overrun.gemini(
        &json!({"usageMetadata":{"toolUsePromptTokenCount":2,"totalTokenCount":11}}),
        &totals,
    );
    overrun.check_totals(Outcome::Terminal);
    assert!(overrun.invalid_usage);
    tool.gemini(
        &json!({"usageMetadata":{"toolUsePromptTokenCount":3}}),
        &totals,
    );
    tool.check_totals(Outcome::Terminal);
    assert!(tool.additional_work && !tool.invalid_usage);
    assert_eq!(tool.usage.totals.output_tokens, Some(2));

    let final_counts = Usage {
        input_tokens: Some(7),
        output_tokens: Some(5),
    };
    obs.gemini(
        &json!({"usageMetadata":{"thoughtsTokenCount":3}}),
        &final_counts,
    );
    obs.check_totals(Outcome::Terminal);
    assert!(!obs.invalid_usage && !obs.additional_work);

    // Even without a candidate count, TEXT must fit the same frame's total.
    for (total, invalid) in [(2, false), (1, true)] {
        let mut split = Observation::default();
        split.gemini(
            &json!({"usageMetadata":{"totalTokenCount":total,
                "candidatesTokensDetails":[{"modality":"TEXT","tokenCount":2}]}}),
            &Usage::default(),
        );
        split.gemini(
            &json!({"usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":2,
                "totalTokenCount":9}}),
            &totals,
        );
        split.check_totals(Outcome::Terminal);
        assert_eq!(split.invalid_usage, invalid, "initial total: {total}");
    }

    // A same-frame overrun isn't a split update, even if replaced later.
    obs.gemini(
        &json!({"usageMetadata":{"candidatesTokenCount":2,
        "candidatesTokensDetails":[{"modality":"TEXT","tokenCount":3}]}}),
        &final_counts,
    );
    obs.gemini(
        &json!({"usageMetadata":{
        "candidatesTokensDetails":[{"modality":"TEXT","tokenCount":0}]}}),
        &final_counts,
    );
    obs.check_totals(Outcome::Terminal);
    assert!(obs.invalid_usage);
}

#[test]
fn gemini_candidate_work_tracks_corrections_not_omissions() {
    use serde_json::json;
    let image = |n| json!({"modality":"IMAGE","tokenCount":n});
    let text = |n| json!({"modality":"TEXT","tokenCount":n});
    let totals = aw_agent_core::completion::Usage {
        input_tokens: None,
        output_tokens: Some(2),
    };
    let extra = |first, last| {
        let mut obs = Observation::default();
        for details in [first, last] {
            obs.gemini(
                &json!({"usageMetadata":{"candidatesTokenCount":2,
                    "candidatesTokensDetails":details}}),
                &totals,
            );
        }
        obs.check_totals(Outcome::Terminal);
        assert!(!obs.invalid_usage);
        obs.additional_work
    };
    assert!(extra(vec![image(1)], vec![text(1)]));
    assert!(extra(
        vec![json!({"modality":"OTHER","tokenCount":1})],
        vec![json!({"modality":"UNKNOWN","tokenCount":0})],
    ));
    assert!(!extra(vec![image(1)], vec![image(0), text(2)]));
}

#[test]
fn gemini_unconfirmed_total_can_precede_thoughts_or_tools() {
    use serde_json::json;
    let profile = Profile::for_endpoint(
        crate::config::ProviderKind::Gemini,
        "https://example.invalid",
    );
    let (tx, rx) = std::sync::mpsc::channel();
    let meter = Meter::new("work", move |attempt| tx.send(attempt).unwrap()).unwrap();
    let totals = aw_agent_core::completion::Usage {
        input_tokens: Some(7),
        output_tokens: Some(2),
    };
    let finish = |total, thoughts, tools, terminal| {
        let mut pending = meter.begin(&profile, "m", None, None);
        pending.report.as_mut().unwrap().quote = Some(micro_quote(&[InputToken, OutputToken]));
        pending.observation().gemini(
            &json!({"usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":2,
                "totalTokenCount":total,"toolUsePromptTokenCount":tools, "thoughtsTokenCount":thoughts}}),
            &totals,
        );
        if terminal {
            pending.terminal(&totals);
        }
        drop(pending);
        rx.try_recv().unwrap().estimate()
    };
    for bad in [
        finish(8, None, None, false),
        finish(12, Some(0), Some(0), false),
        finish(12, None, Some(0), true),
    ] {
        assert!(bad.gaps.contains(&Gap::InconsistentCounters));
    }
    for partial in [
        finish(12, None, Some(0), false),
        finish(12, Some(0), None, false),
    ] {
        assert_eq!(partial.gaps, [Gap::UnconfirmedStream].into());
        assert_eq!(partial.subtotal_pico_usd, Some(9_000_000));
        assert_eq!(partial.total_pico_usd(), None);
    }
}

#[test]
fn gemini_unpriced_modalities_still_bound_partial_usage() {
    use aw_agent_core::completion::Usage;
    use serde_json::json;

    let totals = Usage {
        input_tokens: Some(7),
        output_tokens: Some(2),
    };
    let invalid = |details, total| {
        let mut obs = Observation::default();
        obs.gemini(&json!({"usageMetadata":details}), &Usage::default());
        obs.gemini(
            &json!({"usageMetadata":{
                "promptTokenCount":7,"candidatesTokenCount":2,"totalTokenCount":total
            }}),
            &totals,
        );
        obs.check_totals(Outcome::Terminal);
        assert!(obs.additional_work);
        obs.invalid_usage
    };
    let prompt = json!({"totalTokenCount":5, "candidatesTokenCount":2,
        "promptTokensDetails":[{"modality":"DOCUMENT","tokenCount":4}]});
    let cached = json!({"promptTokenCount":3,
        "cacheTokensDetails":[{"modality":"IMAGE","tokenCount":4}]});
    let candidates = json!({"candidatesTokensDetails":[{"modality":"IMAGE","tokenCount":3}]});
    let tools = json!({"toolUsePromptTokensDetails":[{"modality":"OTHER","tokenCount":3}]});
    assert!(invalid(prompt, 9));
    assert!(invalid(cached, 9));
    assert!(invalid(candidates, 9));
    assert!(!invalid(tools.clone(), 12));

    // Without labels a zero cannot rule out the earlier unpriced tool
    // work. An explicit tool parent still decides the exact split.
    let mut obs = Observation::default();
    obs.gemini(&json!({"usageMetadata":tools}), &Usage::default());
    obs.gemini(
        &json!({"usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":2,
        "totalTokenCount":12,"toolUsePromptTokensDetails":[
            {"modality":"UNKNOWN","tokenCount":0}
        ]}}),
        &totals,
    );
    let mut partial = obs.clone();
    partial.check_totals(Outcome::Terminal);
    assert!(partial.additional_work && !partial.invalid_usage);
    obs.gemini(
        &json!({"usageMetadata":{"toolUsePromptTokenCount":0}}),
        &totals,
    );
    obs.check_totals(Outcome::Terminal);
    assert!(obs.invalid_usage);
}

#[test]
fn token_projection_distinguishes_unknown_and_zero_write_lifetimes() {
    let mut card =
        micro_quote(&[InputToken, OutputToken, CacheReadToken, CacheWriteToken1h]).tariff;
    card.per_unit
        .insert(CacheWriteToken, ReportedRate::Usd("2e-6".into()));
    let writes = Breakdown::from_disjoint_tokens(3, 2, 1, 4, 0, 0).unwrap();
    assert_eq!((writes.write_5m, writes.write_1h), (None, Some(0)));
    let projected = card.token_pricing().unwrap();
    assert_eq!(card.estimate(&writes, None).estimated_micro_usd(), Some(14));
    assert_eq!(
        projected.estimate_with_cache_micro_usd(3, 2, 1, 4),
        Some(14)
    );

    for rate in [
        ReportedRate::Dynamic,
        ReportedRate::Usd("0".into()),
        ReportedRate::Usd("1e-6".into()),
    ] {
        card.per_unit.insert(CacheWriteToken5m, rate);
        let full = card.estimate(&writes, None);
        assert_eq!(full.gaps, [Gap::UnknownWriteLifetime].into());
        assert_eq!(full.estimated_micro_usd(), None);
        let projected = card.token_pricing().unwrap();
        assert_eq!(projected.estimate_with_cache_micro_usd(3, 2, 1, 0), Some(6));
        assert_eq!(projected.estimate_with_cache_micro_usd(3, 2, 1, 4), None);
    }
}

#[test]
fn openai_write_ttl_does_not_supply_the_write_total() {
    use serde_json::json;
    let quote = micro_quote(&[InputToken, OutputToken, CacheWriteToken5m]);
    let mut obs = Observation::default();
    obs.openai(
        &json!({"usage":{"input_tokens":7,"output_tokens":2,
            "input_tokens_details":{"cache_write_tokens_details":{"ttl_5m_tokens":2}}}}),
        "",
        true,
    );
    obs.check_totals(Outcome::Terminal);
    assert!(!obs.invalid_usage);
    let partial = quote.tariff.estimate(&obs.usage, None);
    assert_eq!(partial.gaps, [Gap::MissingDetail(CacheWriteToken)].into());
    assert!(!partial.lines.contains_key(&InputToken));
    assert_eq!(partial.lines[&CacheWriteToken5m].quantity, 2);
    assert_eq!(partial.lines[&OutputToken].quantity, 2);
    assert_eq!(partial.subtotal_pico_usd, Some(4_000_000));
    assert_eq!(partial.estimated_micro_usd(), None);

    // Zero resolves this lifetime only, not the missing parent.
    let mut zero = obs.usage.clone();
    zero.write_5m = Some(0);
    let reduced = quote.tariff.estimate(&zero, None);
    assert_eq!(reduced.gaps, partial.gaps);
    assert_eq!(reduced.subtotal_pico_usd, Some(2_000_000));

    // The cached audio is a read. Other audio and image tokens may be writes.
    let mut media = zero.clone();
    media.cache_read = Some(1);
    media.cached_audio = Some(1);
    media.audio_input = Some(2);
    media.image_tokens = Some(1);
    let card = micro_quote(&[
        InputToken,
        OutputToken,
        AudioInputToken,
        CachedAudioInputToken,
        ImageToken,
    ])
    .tariff;
    let unknown = card.estimate(&media, None);
    assert_eq!(unknown.gaps, reduced.gaps);
    assert_eq!(unknown.subtotal_pico_usd, Some(3_000_000));
    assert_eq!(unknown.lines[&CachedAudioInputToken].quantity, 1);
    assert!(!unknown.lines.contains_key(&AudioInputToken));
    assert!(!unknown.lines.contains_key(&ImageToken));
    media.cache_write = Some(0);
    assert_eq!(card.estimate(&media, None).estimated_micro_usd(), Some(9));

    zero.cache_write = Some(0);
    assert_eq!(
        quote.tariff.estimate(&zero, None).estimated_micro_usd(),
        Some(9)
    );

    let mut audio = obs.usage.clone();
    audio.audio_input = Some(3);
    let overlap = quote.tariff.estimate(&audio, None);
    assert!(overlap.gaps.contains(&Gap::AmbiguousOverlap));
    assert!(!overlap.gaps.contains(&Gap::InconsistentCounters));

    // Reads and writes are disjoint, even with only lower bounds.
    audio.cached_audio = Some(3);
    audio.totals.input_tokens = Some(4);
    assert!(audio.invalid_details(None));

    // Fully cached audio can't be a write.
    audio.totals.input_tokens = Some(7);
    audio.cache_read = Some(3);
    let card = micro_quote(&[
        InputToken,
        OutputToken,
        CacheWriteToken5m,
        CachedAudioInputToken,
    ]);
    let separate = card.tariff.estimate(&audio, None);
    assert_eq!(separate.gaps, partial.gaps);
    assert_eq!(separate.subtotal_pico_usd, Some(7_000_000));

    let with_parent = |n| {
        let mut updated = obs.clone();
        updated.openai(
            &json!({"usage":{"input_tokens_details":{"cache_write_tokens":n}}}),
            "",
            true,
        );
        updated.check_totals(Outcome::Terminal);
        updated
    };
    let known = with_parent(2);
    assert!(!known.invalid_usage);
    let full = quote.tariff.estimate(&known.usage, None);
    assert_eq!(full.lines[&InputToken].quantity, 5);
    assert_eq!(full.estimated_micro_usd(), Some(9));
    assert!(with_parent(1).invalid_usage);
}

#[test]
fn split_usage_checks_the_latest_components_not_an_intermediate_sum() {
    use serde_json::json;
    let mut obs = Observation::default();
    let mut frame = |usage| obs.openai(&json!({"usage":usage}), "", true);
    // Cache and audio may overlap. A detail may precede its updated parent.
    frame(
        json!({"input_tokens":7, "output_tokens":1, "total_tokens":8,
        "input_tokens_details":{"cached_tokens":3,"audio_tokens":5}}),
    );
    frame(json!({"total_tokens":9, "output_tokens_details":{"reasoning_tokens":2}}));
    frame(json!({"output_tokens":2}));
    obs.check_totals(Outcome::Terminal);
    assert!(!obs.invalid_usage);
    assert_eq!(obs.usage.reasoning, Some(2));

    let mut bad = obs.clone();
    bad.openai(&json!({"usage":{"input_tokens":8}}), "", true);
    bad.check_totals(Outcome::Terminal);
    assert!(bad.invalid_usage);

    let mut chat = Observation::default();
    chat.openai(&json!({"usage":{"prompt_cache_miss_tokens":5}}), "", false);
    chat.openai(
        &json!({"usage":{"prompt_tokens":7,"prompt_cache_hit_tokens":3}}),
        "",
        false,
    );
    chat.check_totals(Outcome::Terminal);
    assert!(chat.invalid_usage);

    // No reported prompt count. Reads and even a partial write must fit
    // alongside the completion once all frames have arrived.
    let mut split = Observation::default();
    split.openai(
        &json!({"usage":{"completion_tokens":2,"total_tokens":7}}),
        "",
        false,
    );
    split.openai(
        &json!({"usage":{"prompt_tokens_details":{"cached_tokens":4,
        "cache_write_tokens_details":{"ttl_5m_tokens":2}}}}),
        "",
        false,
    );
    assert!(!split.invalid_usage);
    split.check_totals(Outcome::Terminal);
    assert!(split.invalid_usage);
    assert_eq!(split.usage.totals.input_tokens, None);

    // A complete split must agree with the total even without a prompt counter.
    for (hits, invalid) in [(2, true), (3, false)] {
        let mut split = Observation::default();
        split.openai(
            &json!({"usage":{"completion_tokens":2, "total_tokens":7,
            "prompt_cache_hit_tokens":hits, "prompt_cache_miss_tokens":2}}),
            "",
            false,
        );
        assert_eq!(split.invalid_usage, invalid);
        assert_eq!(split.usage.totals.input_tokens, None);
        if !invalid {
            let card = micro_quote(&[InputToken, OutputToken, CacheReadToken]);
            let partial = card.tariff.estimate(&split.usage, None);
            assert_eq!(partial.gaps, [Gap::MissingInput].into());
            assert!(!partial.lines.contains_key(&InputToken));
        }
    }

    // Only the complete partition bounds modalities. Include overlaps
    // with reads; never price a prompt from hits and misses alone.
    let mut partial = Observation::default();
    partial.openai(
        &json!({"usage":{"prompt_cache_hit_tokens":5,
            "prompt_tokens_details":{"audio_tokens":5,"image_tokens":1,"video_tokens":2}}}),
        "",
        false,
    );
    assert!(!partial.invalid_usage);
    for (misses, invalid) in [(2, true), (3, false)] {
        let mut split = partial.clone();
        split.openai(
            &json!({"usage":{"prompt_cache_miss_tokens":misses}}),
            "",
            false,
        );
        assert!(!split.invalid_usage);
        split.check_totals(Outcome::Unconfirmed);
        assert_eq!(split.invalid_usage, invalid);
        assert_eq!(split.usage.totals.input_tokens, None);
    }
}

#[test]
fn later_updates_cannot_erase_co_reported_subset_overruns() {
    use serde_json::json;
    let revised = |first, last| {
        let mut obs = Observation::default();
        for usage in [first, last] {
            obs.openai(&json!({"usage":usage}), "", true);
        }
        obs.check_totals(Outcome::Terminal);
        obs.invalid_usage
    };
    let input = revised(
        json!({"input_tokens":7,"input_tokens_details":{"audio_tokens":5,"video_tokens":3}}),
        json!({"input_tokens_details":{"video_tokens":0}}),
    );
    let output = revised(
        json!({"output_tokens":3,"output_tokens_details":{"reasoning_tokens":2,"audio_tokens":2}}),
        json!({"output_tokens_details":{"reasoning_tokens":0}}),
    );
    let writes = revised(
        json!({"input_tokens":8,"input_tokens_details":{"cache_write_tokens":3,
            "cache_write_tokens_details":{"ttl_5m_tokens":2,"ttl_1h_tokens":2}}}),
        json!({"input_tokens_details":{"cache_write_tokens":4}}),
    );
    let split_writes = revised(
        json!({"input_tokens":7,"input_tokens_details":{"cached_tokens":5,
            "cache_write_tokens_details":{"ttl_5m_tokens":3}}}),
        json!({"input_tokens_details":{"cache_write_tokens":2,
            "cache_write_tokens_details":{"ttl_5m_tokens":2}}}),
    );
    assert!(split_writes);
    // Even without a hit count, two writes cannot fit in one miss.
    assert!(revised(
        json!({"input_tokens":7, "prompt_cache_miss_tokens":1,
            "input_tokens_details":{"cache_write_tokens_details":{"ttl_5m_tokens":2}}}),
        json!({"prompt_cache_miss_tokens":2}),
    ));

    // Only one token remains for the omitted side, but its details require two.
    let missing_output = revised(
        json!({"input_tokens":2,"total_tokens":3,
            "output_tokens_details":{"reasoning_tokens":2}}),
        json!({"output_tokens":2,"total_tokens":4}),
    );
    let missing_input = revised(
        json!({"output_tokens":2,"total_tokens":3,
            "input_tokens_details":{"audio_tokens":1,"video_tokens":1}}),
        json!({"input_tokens":2,"total_tokens":4}),
    );
    assert!(missing_input);
    assert!(missing_output);

    // Even an exact fit doesn't supply the missing counter.
    let mut partial = Observation::default();
    partial.openai(
        &json!({"usage":{"input_tokens":2,"total_tokens":4,
            "output_tokens_details":{"reasoning_tokens":2}}}),
        "",
        true,
    );
    partial.check_totals(Outcome::Terminal);
    assert!(!partial.invalid_usage);
    assert_eq!(partial.usage.reasoning, Some(2));
    assert_eq!(partial.usage.totals.output_tokens, None);

    let mut messages = Observation::default();
    for usage in [
        json!({"cache_creation_input_tokens":3,"cache_creation":{"ephemeral_5m_input_tokens":4}}),
        json!({"cache_creation_input_tokens":4}),
    ] {
        messages.messages(&json!({"usage":usage}), &Default::default());
    }
    messages.check_totals(Outcome::Terminal);
    assert_eq!([input, output, writes, messages.invalid_usage], [true; 4]);

    // Messages lifetimes are additional to ordinary tokens, even without a write total.
    let ttl = json!({"ephemeral_5m_input_tokens":1});
    for (first, last, overflow) in [
        // Reads and writes must fit even without ordinary input. TTLs are part of writes.
        (
            json!({"cache_read_input_tokens":1,"cache_creation_input_tokens":u64::MAX}),
            json!({"input_tokens":2,"cache_creation_input_tokens":0}),
            true,
        ),
        (
            json!({"cache_read_input_tokens":1,"cache_creation_input_tokens":u64::MAX - 1,
                "cache_creation":ttl}),
            json!({"input_tokens":2,"cache_creation_input_tokens":0,
                "cache_creation":{"ephemeral_5m_input_tokens":0}}),
            false,
        ),
        (
            json!({"input_tokens":u64::MAX,"cache_creation":ttl}),
            json!({"input_tokens":1}),
            true,
        ),
        (
            json!({"input_tokens":u64::MAX}),
            json!({"cache_creation":ttl}),
            true,
        ),
        (
            json!({"input_tokens":u64::MAX}),
            json!({"input_tokens":1,"cache_creation":ttl}),
            false,
        ),
    ] {
        let mut obs = Observation::default();
        for usage in [first, last] {
            obs.messages(&json!({"usage":usage}), &Default::default());
        }
        obs.check_totals(Outcome::Terminal);
        assert_eq!(obs.invalid_usage, overflow);
    }
}

#[test]
fn router_execution_counts_follow_the_last_search_update() {
    use serde_json::json;
    let extra = |early_searches, late_searches| {
        let mut obs = Observation {
            router: true,
            ..Default::default()
        };
        for tools in [
            json!({"tool_calls_executed":2,"tool_calls_requested":4,
                "web_search_requests":early_searches}),
            json!({"web_search_requests":late_searches}),
        ] {
            obs.openai(
                &json!({"usage":{"server_tool_use_details":tools}}),
                "",
                false,
            );
        }
        obs.check_totals(Outcome::Terminal);
        assert!(!obs.invalid_usage);
        obs.additional_work
    };
    assert_eq!((extra(None, 2), extra(Some(2), 1)), (false, true));
}

#[test]
fn router_hosted_work_and_reported_credits_are_independent() {
    use serde_json::json;
    let profile = crate::config::Preset::named("openrouter-responses")
        .unwrap()
        .profile();
    let (tx, rx) = std::sync::mpsc::channel();
    let meter = Meter::new("work", move |report| tx.send(report).unwrap()).unwrap();
    let observe = |details, cost| {
        let mut pending = meter.begin(&profile, "m", None, None);
        pending.report.as_mut().unwrap().quote = Some(micro_quote(&[InputToken, OutputToken]));
        // The final pico-credit would be lost through an f64 round-trip.
        let counts = r#"{"type":"response.in_progress","response":{"usage":{
            "input_tokens":4,"output_tokens":2,"cost":16384.000000000001,
            "cost_details":{"upstream_inference_cost":0.003}}}}"#;
        let end = json!({"type":"response.completed","response":{"usage":{"cost":cost,
            "deferred_tools_details":null,"cost_details":{"server_tool_cost":null}}}});
        for raw in [
            json!({"type":"response.created","response":{"usage":details}}).to_string(),
            counts.into(),
            end.to_string(),
        ] {
            let event: serde_json::Value = serde_json::from_str(&raw).unwrap();
            pending.observation().openai(&event["response"], &raw, true);
        }
        let totals = pending.observation().usage.totals.clone();
        pending.terminal(&totals);
        drop(pending);
        let report = rx.try_recv().unwrap();
        assert!(!report.observation.invalid_usage);
        assert_eq!(
            report.observation.reported_charge,
            Some(Charge {
                currency: Currency::OpenRouterCredits,
                pico: 16_384_000_000_000_001,
            })
        );
        assert!(report.compare(CreditPolicy::UsdOnly).is_none());
        report
    };
    let repeat = json!("16384.0000000000010");
    // Later nulls cannot rule out earlier unpriced work, even with a zero fee.
    for details in [
        json!({"deferred_tools_details":{"opaque":true}}),
        json!({"deferred_tools_details":{}}),
        json!({"cost_details":{"server_tool_cost":0.003}}),
        json!({"cost_details":{"server_tool_cost":0}}),
    ] {
        let report = observe(details, repeat.clone());
        assert!(!report.observation.invalid_charge);
        let partial = report.estimate();
        assert_eq!(partial.gaps, [Gap::AdditionalWork].into());
        assert_eq!(partial.subtotal_pico_usd, Some(6_000_000));
        assert_eq!(partial.total_pico_usd(), None);
        assert!(report.compare(CreditPolicy::AtUsdParity).is_none());
    }
    // A conflicting charge blocks comparison, not the independent quote.
    for (cost, conflict) in [(repeat, false), (json!("16384"), true)] {
        let report = observe(json!({}), cost);
        assert_eq!(report.observation.invalid_charge, conflict);
        assert_eq!(report.estimate().total_pico_usd(), Some(6_000_000));
        assert_eq!(
            report.compare(CreditPolicy::AtUsdParity),
            (!conflict).then_some(Comparison {
                nominal_credit_parity: true,
                reported_minus_estimated_pico_usd: 16_383_999_994_000_001,
            })
        );
    }
}

#[test]
fn contradictory_totals_do_not_discard_the_independent_charge() {
    let raw = r#"{"usage":{"prompt_tokens":4,"completion_tokens":2,"total_tokens":5,
        "cost":9999.000000000001,"is_byok":true,
        "server_tool_use_details":{"tool_calls_requested":5,"tool_calls_executed":3,"web_search_requests":2}}}"#;
    let mut obs = Observation {
        router: true,
        ..Default::default()
    };
    obs.openai(&serde_json::from_str(raw).unwrap(), raw, false);
    obs.check_totals(Outcome::Terminal);
    assert!(obs.invalid_usage && obs.additional_work);
    assert_eq!(obs.usage.web_searches, Some(2));
    assert_eq!(obs.byok, Some(true));
    let charge = obs.reported_charge.unwrap();
    assert_eq!(charge.pico, 9_999_000_000_000_001);
    let changed = r#"{"usage":{"cost":0}}"#;
    obs.openai(&serde_json::from_str(changed).unwrap(), changed, false);
    assert!(obs.invalid_charge);
    assert_eq!(obs.reported_charge, Some(charge));

    // An omitted hit count does not excuse more misses than prompt tokens.
    let raw = r#"{"usage":{"prompt_tokens":2,"prompt_cache_miss_tokens":3}}"#;
    let mut partial = Observation::default();
    partial.openai(&serde_json::from_str(raw).unwrap(), raw, false);
    assert!(partial.invalid_usage);
}

#[test]
fn per_image_and_web_fees_require_quantities_not_token_counts() {
    let mut tariff = ReportedTariff::default();
    for (unit, usd) in [
        (InputToken, "0"),
        (OutputToken, "0"),
        (ImageInput, "0.01"),
        (WebSearch, "0.02"),
    ] {
        tariff.per_unit.insert(unit, ReportedRate::Usd(usd.into()));
    }
    let mut usage = Breakdown::from_disjoint_tokens(12, 3, 0, 0, 0, 0).unwrap();
    usage.input_images = Some(2);
    usage.web_searches = None;
    let partial = tariff.estimate(&usage, None);
    assert!(partial.gaps.contains(&Gap::MissingDetail(WebSearch)));
    assert_eq!(partial.subtotal_pico_usd, Some(20_000_000_000));
    usage.web_searches = Some(1);
    // A flat fee is known even when the token split is not.
    usage.image_tokens = None;
    let unknown = tariff.estimate(&usage, None);
    assert!(unknown.gaps.contains(&Gap::MissingDetail(ImageToken)));
    assert_eq!(unknown.lines[&ImageInput].quantity, 2);
    assert!(!unknown.lines.contains_key(&InputToken));
    usage.cache_read = Some(1);
    let cached = tariff.estimate(&usage, None);
    assert!(cached.gaps.contains(&Gap::AmbiguousOverlap));
    assert_eq!(cached.subtotal_pico_usd, Some(40_000_000_000), "{cached:?}");
    assert_eq!(cached.lines[&ImageInput].quantity, 2);
    assert_eq!(cached.lines[&WebSearch].quantity, 1);
    assert_eq!(cached.lines.len(), 2);
    assert_eq!(cached.total_pico_usd(), None);
    usage.cache_read = Some(13);
    let invalid = tariff.estimate(&usage, None);
    assert!(invalid.gaps.contains(&Gap::InconsistentCounters));
    assert!(!invalid.lines.contains_key(&ImageInput));

    usage.cache_read = Some(0);
    usage.image_tokens = Some(0);
    assert_eq!(
        tariff.estimate(&usage, None).estimated_micro_usd(),
        Some(40_000)
    );
    tariff
        .per_unit
        .insert(ImageToken, ReportedRate::Usd("0.001".into()));
    let dual = tariff.estimate(&usage, None);
    assert!(dual.gaps.contains(&Gap::AmbiguousOverlap));
    assert!(!dual.lines.contains_key(&ImageInput));
    assert_eq!(dual.subtotal_pico_usd, Some(20_000_000_000));
}

#[test]
fn precision_dynamic_rates_and_zero_cost_are_distinct() {
    let mut quote = Quote {
        model: "test".into(),
        origin: PriceOrigin::ProviderReported,
        observed_at: Some(0),
        tariff: ReportedTariff::default(),
    };
    let usage = Breakdown::from_disjoint_tokens(1, 1, 0, 0, 0, 0).unwrap();
    for unit in [InputToken, OutputToken] {
        quote
            .tariff
            .per_unit
            .insert(unit, ReportedRate::Usd("0.00000025".into()));
    }
    let full = estimate(Some(&quote), &usage, Some(1));
    assert_eq!(
        full.estimated_micro_usd(),
        Some(1),
        "round the sum, not each term"
    );
    let free = Charge::parse(Currency::OpenRouterCredits, "0").unwrap();
    assert!(full.compare(free, CreditPolicy::UsdOnly).is_none());
    assert_eq!(
        full.compare(free, CreditPolicy::AtUsdParity)
            .unwrap()
            .reported_minus_estimated_pico_usd,
        -500_000
    );
    assert!(Charge::parse(Currency::Usd, "0.0000000000001").is_err());
    assert_eq!(
        Charge::parse(Currency::Usd, "1.0000000000010")
            .unwrap()
            .pico,
        1_000_000_000_001
    );
    for (rate, gap) in [
        (ReportedRate::Dynamic, Gap::DynamicRate(InputToken)),
        (
            ReportedRate::Usd("1e-14".into()),
            Gap::RatePrecision(InputToken),
        ),
        (
            ReportedRate::Usd("18446744.073709551615".into()),
            Gap::Overflow,
        ),
    ] {
        quote.tariff.per_unit.insert(InputToken, rate);
        let incomplete = estimate(Some(&quote), &usage, Some(1));
        assert!(incomplete.gaps.contains(&gap));
        assert!(incomplete.total_pico_usd().is_none());
    }
}
