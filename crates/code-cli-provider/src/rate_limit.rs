use chrono::{DateTime, Utc};
use reqwest::header::HeaderMap;

use crate::types::{RateLimitBucket, RateLimitSnapshot};

pub fn openai_headers(provider: &str, headers: &HeaderMap) -> Option<RateLimitSnapshot> {
    let buckets = [
        header_bucket(
            "req",
            headers,
            "x-ratelimit-limit-requests",
            "x-ratelimit-remaining-requests",
            "x-ratelimit-reset-requests",
        ),
        header_bucket(
            "tok",
            headers,
            "x-ratelimit-limit-tokens",
            "x-ratelimit-remaining-tokens",
            "x-ratelimit-reset-tokens",
        ),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();

    snapshot(provider, buckets)
}

pub fn anthropic_headers(provider: &str, headers: &HeaderMap) -> Option<RateLimitSnapshot> {
    let buckets = [
        header_bucket(
            "req",
            headers,
            "anthropic-ratelimit-requests-limit",
            "anthropic-ratelimit-requests-remaining",
            "anthropic-ratelimit-requests-reset",
        ),
        header_bucket(
            "tok",
            headers,
            "anthropic-ratelimit-tokens-limit",
            "anthropic-ratelimit-tokens-remaining",
            "anthropic-ratelimit-tokens-reset",
        ),
        header_bucket(
            "in",
            headers,
            "anthropic-ratelimit-input-tokens-limit",
            "anthropic-ratelimit-input-tokens-remaining",
            "anthropic-ratelimit-input-tokens-reset",
        ),
        header_bucket(
            "out",
            headers,
            "anthropic-ratelimit-output-tokens-limit",
            "anthropic-ratelimit-output-tokens-remaining",
            "anthropic-ratelimit-output-tokens-reset",
        ),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();

    snapshot(provider, buckets)
}

pub fn cli_json(provider: &str, json: &serde_json::Value) -> Option<RateLimitSnapshot> {
    let mut buckets = Vec::new();
    collect_cli_buckets(json, &mut buckets);
    snapshot(provider, buckets)
}

fn snapshot(provider: &str, buckets: Vec<RateLimitBucket>) -> Option<RateLimitSnapshot> {
    if buckets.is_empty() {
        None
    } else {
        Some(RateLimitSnapshot {
            provider: provider.to_string(),
            buckets,
        })
    }
}

fn header_bucket(
    name: &str,
    headers: &HeaderMap,
    limit_key: &str,
    remaining_key: &str,
    reset_key: &str,
) -> Option<RateLimitBucket> {
    let limit = header_u64(headers, limit_key);
    let remaining = header_u64(headers, remaining_key);
    let reset_after_secs = header_str(headers, reset_key).and_then(parse_reset_after_secs);
    if limit.is_none() && remaining.is_none() && reset_after_secs.is_none() {
        return None;
    }
    Some(RateLimitBucket {
        name: name.to_string(),
        limit,
        remaining,
        used_percent: used_percent(limit, remaining),
        reset_after_secs,
    })
}

fn header_str<'a>(headers: &'a HeaderMap, key: &str) -> Option<&'a str> {
    headers.get(key).and_then(|value| value.to_str().ok())
}

fn header_u64(headers: &HeaderMap, key: &str) -> Option<u64> {
    header_str(headers, key).and_then(parse_u64ish)
}

fn used_percent(limit: Option<u64>, remaining: Option<u64>) -> Option<u8> {
    let limit = limit?;
    let remaining = remaining?;
    if limit == 0 {
        return None;
    }
    let used = limit.saturating_sub(remaining).min(limit);
    Some(((used * 100) / limit).min(100) as u8)
}

fn parse_reset_after_secs(value: &str) -> Option<u64> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(seconds) = trimmed.parse::<u64>() {
        return Some(seconds);
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        let now = Utc::now();
        return dt
            .with_timezone(&Utc)
            .signed_duration_since(now)
            .to_std()
            .ok()
            .map(|duration| duration.as_secs());
    }
    parse_compact_duration(trimmed)
}

fn parse_compact_duration(value: &str) -> Option<u64> {
    let mut total = 0u64;
    let mut consumed = false;
    let mut chars = value.chars().peekable();

    while let Some(ch) = chars.next() {
        if !ch.is_ascii_digit() {
            continue;
        }

        let mut digits = String::from(ch);
        while let Some(next) = chars.peek().copied() {
            if !next.is_ascii_digit() {
                break;
            }
            digits.push(next);
            chars.next();
        }
        let amount = digits.parse::<u64>().ok()?;
        let Some(unit) = chars.next() else {
            break;
        };
        match unit {
            'd' => total = total.saturating_add(amount.saturating_mul(86_400)),
            'h' => total = total.saturating_add(amount.saturating_mul(3_600)),
            'm' if chars.peek() == Some(&'s') => {
                chars.next();
                total = total.saturating_add(amount.div_ceil(1_000));
            }
            'm' => total = total.saturating_add(amount.saturating_mul(60)),
            's' => total = total.saturating_add(amount),
            _ => {}
        }
        consumed = true;
    }

    if consumed { Some(total) } else { None }
}

fn collect_cli_buckets(value: &serde_json::Value, buckets: &mut Vec<RateLimitBucket>) {
    match value {
        serde_json::Value::Array(items) => {
            for item in items {
                collect_cli_buckets(item, buckets);
            }
        }
        serde_json::Value::Object(map) => {
            if let Some(bucket) = object_bucket(map) {
                buckets.push(bucket);
            }
            for (key, child) in map {
                if is_rate_limit_key(key) {
                    collect_cli_buckets(child, buckets);
                }
            }
        }
        _ => {}
    }
}

fn object_bucket(map: &serde_json::Map<String, serde_json::Value>) -> Option<RateLimitBucket> {
    let name = string_field(map, &["name", "window", "label", "type", "key"])?;
    let name = compact_bucket_name(&name);
    let limit = u64_field(map, &["limit", "max", "total", "quota"]);
    let remaining = u64_field(map, &["remaining", "left", "available"]);
    let used_percent = u64_field(
        map,
        &[
            "used_percent",
            "usage_percent",
            "percent_used",
            "used_pct",
            "percent",
            "percentage",
            "pct",
        ],
    )
    .map(|value| value.min(100) as u8)
    .or_else(|| used_percent(limit, remaining));
    let reset_after_secs = u64_field(
        map,
        &[
            "reset_seconds",
            "reset_after_seconds",
            "resets_in_seconds",
            "seconds_until_reset",
        ],
    )
    .or_else(|| {
        string_field(map, &["reset", "reset_at", "resets_at", "resets_in"])
            .and_then(|value| parse_reset_after_secs(&value))
    });

    if limit.is_none()
        && remaining.is_none()
        && used_percent.is_none()
        && reset_after_secs.is_none()
    {
        return None;
    }
    Some(RateLimitBucket {
        name,
        limit,
        remaining,
        used_percent,
        reset_after_secs,
    })
}

fn is_rate_limit_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    lower.contains("rate_limit") || lower.contains("quota") || lower.contains("usage_limit")
}

fn compact_bucket_name(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.contains("week") || lower == "7d" {
        "wk".to_string()
    } else if lower.contains("5h") || lower.contains("five") {
        "5h".to_string()
    } else if lower.contains("sonnet") {
        "sn".to_string()
    } else if lower.contains("request") {
        "req".to_string()
    } else if lower.contains("input") {
        "in".to_string()
    } else if lower.contains("output") {
        "out".to_string()
    } else if lower.contains("token") {
        "tok".to_string()
    } else {
        name.chars()
            .filter(|ch| ch.is_ascii_alphanumeric())
            .take(8)
            .collect::<String>()
            .to_ascii_lowercase()
    }
}

fn string_field(map: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| map.get(*key).and_then(|value| value.as_str()))
        .map(ToOwned::to_owned)
}

fn u64_field(map: &serde_json::Map<String, serde_json::Value>, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|key| {
        map.get(*key).and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_f64().map(|value| value.max(0.0) as u64))
                .or_else(|| value.as_str().and_then(parse_u64ish))
        })
    })
}

fn parse_u64ish(value: &str) -> Option<u64> {
    value
        .trim()
        .trim_end_matches('%')
        .trim_end_matches(".0")
        .parse::<u64>()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderMap, HeaderValue};
    use serde_json::json;

    #[test]
    fn parses_openai_headers() {
        let mut headers = HeaderMap::new();
        headers.insert("x-ratelimit-limit-tokens", HeaderValue::from_static("100"));
        headers.insert(
            "x-ratelimit-remaining-tokens",
            HeaderValue::from_static("75"),
        );
        headers.insert("x-ratelimit-reset-tokens", HeaderValue::from_static("6m0s"));

        let snapshot = openai_headers("openai", &headers).unwrap();
        let tok = snapshot
            .buckets
            .iter()
            .find(|bucket| bucket.name == "tok")
            .unwrap();

        assert_eq!(tok.used_percent, Some(25));
        assert_eq!(tok.reset_after_secs, Some(360));
    }

    #[test]
    fn parses_cli_quota_shapes() {
        let json = json!({
            "type": "rate_limit_event",
            "rate_limits": [
                { "name": "5h", "used_percent": 7, "resets_in_seconds": 4920 },
                { "name": "weekly", "used_percent": 9, "resets_in_seconds": 496800 }
            ]
        });

        let snapshot = cli_json("openai", &json).unwrap();

        assert_eq!(snapshot.buckets[0].name, "5h");
        assert_eq!(snapshot.buckets[1].name, "wk");
    }
}
