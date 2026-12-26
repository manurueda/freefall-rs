//! How a model is written: `vendor:model`.

/// `"openrouter:google/gemini-3.1-flash-lite"` as `("openrouter", "google/gemini-3.1-flash-lite")`.
pub fn split_spec(spec: &str) -> (String, &str) {
    let (vendor, rest) = spec.split_once(':').unwrap_or((spec, ""));
    (vendor.trim().to_lowercase(), rest.trim())
}

/// The name of a model without the `models/` that Google writes before it.
pub fn bare_model(name: &str) -> &str {
    name.strip_prefix("models/").unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_split_at_the_first_colon() {
        assert_eq!(
            split_spec("OpenRouter: google/x:free"),
            ("openrouter".into(), "google/x:free")
        );
        assert_eq!(split_spec("local"), ("local".into(), ""));
    }
}
