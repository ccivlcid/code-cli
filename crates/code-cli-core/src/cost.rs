/// Estimate cost based on model and token usage.
/// Prices are approximate USD per million tokens and may change.
/// Last updated: 2026-04.
pub fn estimate_cost(model: &str, input_tokens: u32, output_tokens: u32) -> f64 {
    let (input_price, output_price) = model_pricing(model);
    let input_cost = input_tokens as f64 * input_price / 1_000_000.0;
    let output_cost = output_tokens as f64 * output_price / 1_000_000.0;
    input_cost + output_cost
}

/// Price per million tokens (input, output) in USD.
/// Prices are approximate and may change — check provider pricing pages for current rates.
fn model_pricing(model: &str) -> (f64, f64) {
    if model.contains("claude-opus-4-7") || model.contains("claude-opus-4-6") {
        return (5.0, 25.0);
    }
    if model.contains("opus") {
        return (15.0, 75.0);
    }
    if model.contains("sonnet") {
        return (3.0, 15.0);
    }
    if model.contains("haiku") {
        return (0.25, 1.25);
    }
    if model.contains("gpt-5.5") {
        return (5.0, 30.0);
    }
    if model.contains("gpt-5.4-pro") {
        return (30.0, 180.0);
    }
    if model.contains("gpt-5.4-mini") {
        return (0.75, 4.50);
    }
    if model.contains("gpt-5.4-nano") {
        return (0.20, 1.25);
    }
    if model.contains("gpt-5.4") {
        return (2.50, 15.0);
    }
    if model.contains("gpt-5.2-pro") {
        return (21.0, 168.0);
    }
    if model.contains("gpt-5.2-codex") {
        return (1.75, 14.0);
    }
    if model.contains("gpt-5.2") {
        return (1.75, 14.0);
    }
    if model.contains("gpt-5-pro") {
        return (15.0, 120.0);
    }
    if model.contains("gpt-5-mini") {
        return (0.25, 2.0);
    }
    if model.contains("gpt-5-nano") {
        return (0.05, 0.40);
    }
    if model.contains("gpt-5") {
        return (1.25, 10.0);
    }
    if model.contains("gpt-4o") {
        return (2.50, 10.0);
    }
    if model.contains("gpt-4-turbo") {
        return (10.0, 30.0);
    }
    if model.contains("o3-mini") {
        return (1.10, 4.40);
    }
    if model.contains("o4-mini") {
        return (1.10, 4.40);
    }
    if model.contains("gemini-3.1-pro") {
        return (2.0, 12.0);
    }
    if model.contains("gemini-3.1-flash-lite") {
        return (0.25, 1.50);
    }
    if model.contains("gemini-3-flash") {
        return (0.50, 3.0);
    }
    if model.contains("gemini-2.5-pro") {
        return (1.25, 10.0);
    }
    if model.contains("gemini-2.5-flash-lite") {
        return (0.10, 0.40);
    }
    if model.contains("gemini-2.5-flash") {
        return (0.30, 2.50);
    }
    // Unknown model: return zero so cost display is hidden
    (0.0, 0.0)
}

/// Format cost as a compact USD string.
pub fn format_cost(cost: f64) -> String {
    if cost < 0.01 {
        format!("${:.4}", cost)
    } else if cost < 1.0 {
        format!("${:.3}", cost)
    } else {
        format!("${:.2}", cost)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_estimate_cost_sonnet() {
        // 1000 input + 500 output on sonnet: (1000*3 + 500*15) / 1_000_000
        let cost = estimate_cost("claude-sonnet-4-6", 1000, 500);
        let expected = (1000.0 * 3.0 + 500.0 * 15.0) / 1_000_000.0;
        assert!((cost - expected).abs() < 1e-9);
    }

    #[test]
    fn test_estimate_cost_gpt52() {
        let cost = estimate_cost("gpt-5.2", 1_000_000, 1_000_000);
        assert!((cost - 15.75).abs() < 1e-9);
    }

    #[test]
    fn test_estimate_cost_gpt55() {
        let cost = estimate_cost("gpt-5.5", 1_000_000, 1_000_000);
        assert!((cost - 35.0).abs() < 1e-9);
    }

    #[test]
    fn test_estimate_cost_gemini31_pro() {
        let cost = estimate_cost("gemini-3.1-pro-preview", 1_000_000, 1_000_000);
        assert!((cost - 14.0).abs() < 1e-9);
    }

    #[test]
    fn test_estimate_cost_gemini25_flash_specificity() {
        let cost = estimate_cost("gemini-2.5-flash-lite", 1_000_000, 1_000_000);
        assert!((cost - 0.50).abs() < 1e-9);
    }

    #[test]
    fn test_format_cost_small() {
        assert_eq!(format_cost(0.001234), "$0.0012");
    }

    #[test]
    fn test_format_cost_medium() {
        assert_eq!(format_cost(0.123), "$0.123");
    }

    #[test]
    fn test_format_cost_large() {
        assert_eq!(format_cost(1.5), "$1.50");
    }

    #[test]
    fn test_unknown_model_zero_cost() {
        let cost = estimate_cost("some-unknown-model", 1_000_000, 1_000_000);
        assert_eq!(cost, 0.0);
    }
}
