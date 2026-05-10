use crate::App;
use code_cli_provider::oauth_usage::PollSnapshot;
use code_cli_provider::{RateLimitBucket, RateLimitSnapshot};
use std::time::Duration;
use unicode_width::UnicodeWidthStr;

/// Stale-fallback threshold for polled snapshots. Matches OMC HUD's
/// `MAX_STALE_DATA_MS` so behavior is consistent across surfaces.
const MAX_STALE_AGE: Duration = Duration::from_secs(900);

/// Priority order for polled buckets. Drives the width-budget renderer.
const PRIORITY: &[&str] = &["5h", "wk", "op", "sn"];

pub(super) fn quota_window_status(app: &App, area_width: u16) -> String {
    let polled_snapshot = if app.provider_name == "anthropic" {
        app.oauth_poll_rx.as_ref().map(|rx| rx.borrow().clone())
    } else {
        None
    };
    let stream_snap = app.stream_rate_limits.as_ref();
    let polled_age = app.polled_rate_limits_at.map(|t| t.elapsed());
    compose_quota_status(
        polled_snapshot.as_ref(),
        stream_snap,
        polled_age,
        app.provider_mode.as_str(),
        area_width,
    )
}

/// Pure-data composition of the quota status segment. Extracted so tests can
/// exercise the full state-precedence + merge + width-budget pipeline without
/// constructing a full `App`.
fn compose_quota_status(
    polled: Option<&PollSnapshot>,
    stream: Option<&RateLimitSnapshot>,
    polled_age: Option<Duration>,
    provider_mode: &str,
    area_width: u16,
) -> String {
    if let Some(PollSnapshot::AuthFailed) = polled {
        return "rl:offline".to_string();
    }
    if let Some(PollSnapshot::AuthDeprecated) = polled {
        return "rl:auth-deprecated".to_string();
    }
    let merged = merge_buckets(polled, stream, polled_age);
    if merged.is_empty() {
        if provider_mode == "cli" {
            return "quota:pending".to_string();
        }
        return "rl:pending".to_string();
    }
    format_with_width_budget(&merged, area_width)
}

/// Merge polled (account-wide) buckets with stream (per-minute) buckets. Polled
/// buckets win for any bucket they provide when fresh; stream provides
/// per-minute buckets and acts as a per-bucket fallback when polled is stale.
fn merge_buckets(
    polled: Option<&PollSnapshot>,
    stream: Option<&RateLimitSnapshot>,
    polled_age: Option<Duration>,
) -> Vec<RateLimitBucket> {
    let stale = polled_age.map(|a| a > MAX_STALE_AGE).unwrap_or(true);
    let polled_buckets: &[RateLimitBucket] = match polled {
        Some(PollSnapshot::Active(snap)) if !stale => &snap.buckets,
        _ => &[],
    };

    let mut out: Vec<RateLimitBucket> = Vec::with_capacity(polled_buckets.len() + 4);
    for b in polled_buckets {
        out.push(b.clone());
    }
    let polled_names: std::collections::HashSet<&str> =
        polled_buckets.iter().map(|b| b.name.as_str()).collect();
    if let Some(stream) = stream {
        for b in &stream.buckets {
            if polled_names.contains(b.name.as_str()) {
                continue;
            }
            out.push(b.clone());
        }
    }
    out
}

/// Greedy width-budget renderer. Priority buckets render in the canonical
/// order; if even `5h` alone with reset suffix doesn't fit, drop the suffix.
fn format_with_width_budget(buckets: &[RateLimitBucket], area_width: u16) -> String {
    let budget = std::cmp::min((area_width / 3) as usize, 40);

    let mut sorted_priority: Vec<&RateLimitBucket> = buckets
        .iter()
        .filter(|b| PRIORITY.contains(&b.name.as_str()))
        .collect();
    sorted_priority.sort_by_key(|b| {
        PRIORITY
            .iter()
            .position(|p| p == &b.name.as_str())
            .unwrap_or(usize::MAX)
    });

    let mut parts: Vec<String> = Vec::new();
    let mut used: usize = 0;
    for b in &sorted_priority {
        let s = format_rate_limit_bucket(b);
        let s_len = UnicodeWidthStr::width(s.as_str());
        let separator = if parts.is_empty() { 0 } else { 1 };
        if used + separator + s_len > budget {
            // Fallback for the very first priority bucket: try without the
            // reset suffix so we still surface the percentage on tiny widths.
            if parts.is_empty() {
                let stripped = format_bucket_no_reset(b);
                let st_len = UnicodeWidthStr::width(stripped.as_str());
                if st_len <= budget {
                    parts.push(stripped);
                }
            }
            break;
        }
        used += separator + s_len;
        parts.push(s);
    }

    if parts.is_empty() {
        return "rl:pending".to_string();
    }
    parts.join(" ")
}

fn format_rate_limit_bucket(bucket: &RateLimitBucket) -> String {
    let mut text = if let Some(used_percent) = bucket.used_percent {
        format!("{}:{}%", bucket.name, used_percent)
    } else if let (Some(limit), Some(remaining)) = (bucket.limit, bucket.remaining) {
        format!("{}:{}/{}", bucket.name, remaining, limit)
    } else if let Some(remaining) = bucket.remaining {
        format!("{}:{} left", bucket.name, remaining)
    } else {
        bucket.name.clone()
    };
    if let Some(reset_after_secs) = bucket.reset_after_secs {
        text.push_str(&format!("({})", format_duration_short(reset_after_secs)));
    }
    text
}

fn format_bucket_no_reset(bucket: &RateLimitBucket) -> String {
    if let Some(used_percent) = bucket.used_percent {
        format!("{}:{}%", bucket.name, used_percent)
    } else if let (Some(limit), Some(remaining)) = (bucket.limit, bucket.remaining) {
        format!("{}:{}/{}", bucket.name, remaining, limit)
    } else if let Some(remaining) = bucket.remaining {
        format!("{}:{} left", bucket.name, remaining)
    } else {
        bucket.name.clone()
    }
}

fn format_duration_short(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let secs = seconds % 60;

    if days > 0 {
        if hours > 0 {
            format!("{days}d{hours}h")
        } else {
            format!("{days}d")
        }
    } else if hours > 0 {
        if minutes > 0 {
            format!("{hours}h{minutes}m")
        } else {
            format!("{hours}h")
        }
    } else if minutes > 0 {
        if secs > 0 {
            format!("{minutes}m{secs}s")
        } else {
            format!("{minutes}m")
        }
    } else {
        format!("{secs}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bucket(name: &str, used: u8, reset: Option<u64>) -> RateLimitBucket {
        RateLimitBucket {
            name: name.to_string(),
            used_percent: Some(used),
            reset_after_secs: reset,
            ..Default::default()
        }
    }

    fn polled_active(buckets: Vec<RateLimitBucket>) -> PollSnapshot {
        PollSnapshot::Active(RateLimitSnapshot {
            provider: "anthropic".to_string(),
            buckets,
        })
    }

    #[test]
    fn formats_quota_buckets_with_reset_windows() {
        let snapshot = RateLimitSnapshot {
            provider: "openai".to_string(),
            buckets: vec![bucket("5h", 7, Some(4_920)), bucket("wk", 9, Some(496_800))],
        };

        // Wide budget -> both buckets render with their reset suffixes.
        assert_eq!(
            format_with_width_budget(&snapshot.buckets, 120),
            "5h:7%(1h22m) wk:9%(5d18h)"
        );
    }

    #[test]
    fn renders_four_anthropic_buckets() {
        // Without reset suffixes, four `name:NN%` buckets total 24 chars +
        // 3 separators = 27, well under the 40-col cap.
        let snapshot = polled_active(vec![
            bucket("5h", 0, None),
            bucket("wk", 18, None),
            bucket("sn", 2, None),
            bucket("op", 7, None),
        ]);
        let merged = merge_buckets(Some(&snapshot), None, Some(Duration::from_secs(0)));
        let rendered = format_with_width_budget(&merged, 240);
        assert!(rendered.contains("5h:0%"), "got: {}", rendered);
        assert!(rendered.contains("wk:18%"), "got: {}", rendered);
        assert!(rendered.contains("op:7%"), "got: {}", rendered);
        assert!(rendered.contains("sn:2%"), "got: {}", rendered);
        // Priority order: 5h > wk > op > sn.
        let pos5h = rendered.find("5h:").unwrap();
        let poswk = rendered.find("wk:").unwrap();
        let posop = rendered.find("op:").unwrap();
        let possn = rendered.find("sn:").unwrap();
        assert!(pos5h < poswk && poswk < posop && posop < possn);
    }

    #[test]
    fn prefers_polled_over_stream_buckets() {
        let polled = polled_active(vec![bucket("5h", 1, Some(7_200))]);
        let stream = RateLimitSnapshot {
            provider: "anthropic".to_string(),
            buckets: vec![bucket("5h", 99, Some(60))],
        };
        let merged = merge_buckets(Some(&polled), Some(&stream), Some(Duration::from_secs(0)));
        // Polled snapshot must win: only one `5h` bucket, with the polled value.
        let fives: Vec<&RateLimitBucket> = merged.iter().filter(|b| b.name == "5h").collect();
        assert_eq!(fives.len(), 1);
        assert_eq!(fives[0].used_percent, Some(1));
    }

    #[test]
    fn width_budget_picks_priority_buckets_first() {
        let merged = vec![
            bucket("5h", 7, Some(7_200)),
            bucket("wk", 18, Some(60_000)),
            bucket("sn", 2, Some(60_000)),
            bucket("op", 7, Some(60_000)),
        ];
        // area_width=30 -> budget = min(10, 40) = 10. "5h:7%(2h)" is 9 chars.
        let rendered = format_with_width_budget(&merged, 30);
        assert!(rendered.starts_with("5h:7%"));
        assert!(!rendered.contains("wk"));
        assert!(!rendered.contains("sn"));
        assert!(!rendered.contains("op"));
    }

    #[test]
    fn width_budget_drops_reset_suffix_when_tight() {
        let merged = vec![bucket("5h", 7, Some(7_200))];
        // area_width=15 -> budget = min(5, 40) = 5. "5h:7%(2h)" (9 chars)
        // does not fit so the suffix is dropped, leaving "5h:7%" (5 chars).
        let rendered = format_with_width_budget(&merged, 15);
        assert_eq!(rendered, "5h:7%");
    }

    #[test]
    fn stale_polled_falls_back_to_stream_per_bucket() {
        let polled = polled_active(vec![bucket("5h", 1, Some(7_200))]);
        let stream = RateLimitSnapshot {
            provider: "anthropic".to_string(),
            buckets: vec![bucket("5h", 99, Some(60))],
        };
        // 20 minutes old -> stale -> stream wins for 5h.
        let merged = merge_buckets(
            Some(&polled),
            Some(&stream),
            Some(Duration::from_secs(20 * 60)),
        );
        let fives: Vec<&RateLimitBucket> = merged.iter().filter(|b| b.name == "5h").collect();
        assert_eq!(fives.len(), 1);
        assert_eq!(fives[0].used_percent, Some(99));
    }

    #[test]
    fn auth_failed_renders_offline() {
        let snap = PollSnapshot::AuthFailed;
        let rendered = compose_quota_status(Some(&snap), None, None, "api", 120);
        assert_eq!(rendered, "rl:offline");
    }

    #[test]
    fn auth_deprecated_renders_sentinel() {
        let snap = PollSnapshot::AuthDeprecated;
        let rendered = compose_quota_status(Some(&snap), None, None, "api", 120);
        assert_eq!(rendered, "rl:auth-deprecated");
    }

    #[test]
    fn pending_falls_back_to_sentinel() {
        // Pending + no stream data -> rl:pending.
        let snap = PollSnapshot::Pending;
        let rendered = compose_quota_status(Some(&snap), None, None, "api", 120);
        assert_eq!(rendered, "rl:pending");
        // CLI mode uses a different sentinel.
        let rendered = compose_quota_status(Some(&snap), None, None, "cli", 120);
        assert_eq!(rendered, "quota:pending");
    }
}
