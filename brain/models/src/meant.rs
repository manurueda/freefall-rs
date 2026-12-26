//! What a service means when it refuses a request. They agree on little: that
//! nobody has paid comes as 400, 402, 403 and 429. So its words decide, and its
//! number only where they say nothing.

use dardo_providers::{Provider, Trouble, Where};
use dardo_text::text::prefix;

/// So much of the name of a model is shown.
pub const MAX_MODEL: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meant {
    /// It is none of their keys, or it may not do this. Or it got none.
    Key,
    /// Nothing is left to pay with.
    Money,
    /// All that one gets there for now is used up.
    Limit,
    /// They have no such model, or not for this user.
    Model,
    /// The model takes no pictures.
    Pictures,
    /// The model has no room for all that it was told.
    Room,
    /// Somebody answers there who offers no models.
    Address,
    /// They have too much to do, or a problem of their own.
    Busy,
}

const MONEY: [&str; 13] = [
    "insufficient_quota",
    "credit balance",
    "credit_balance",
    "insufficient balance",
    "insufficient_balance",
    "insufficient credit",
    "insufficient_credit",
    "out of credits",
    "billing_not_configured",
    "exceeded_current_quota",
    "arrearage",
    "spend limit",
    "spending limit",
];
const MODEL: [&str; 12] = [
    "model_not_found",
    "modelnotfound",
    "model not found",
    "model not exist",
    "model is not exist",
    "unknown model",
    "invalid model",
    "invalid_model",
    "no such model",
    "not a valid model",
    "deploymentnotfound",
    "no endpoints found",
];
/// Of a model.
const IS_NOT_THERE: [&str; 5] = [
    "does not exist",
    "is not found",
    "not have access",
    "n't have access",
    "is not supported when",
];
const ROOM: [&str; 7] = [
    "context length",
    "context_length",
    "context size",
    "context_size",
    "context window",
    "prompt is too long",
    "input token count",
];
const KEY: [&str; 9] = [
    "incorrect api key",
    "invalid api key",
    "invalid_api_key",
    "api key not valid",
    "api_key_invalid",
    "invalid x-api-key",
    "authentication_error",
    "unauthenticated",
    "unauthorized",
];
const LIMIT: [&str; 7] = [
    "rate limit",
    "rate_limit",
    "usage limit",
    "usage_limit",
    "quota_exceeded",
    "resource_exhausted",
    "too many requests",
];
const BUSY: [&str; 4] = ["overloaded", "server_error", "server error", "internal error"];

impl Meant {
    /// `code`: the number of HTTP, if there is one. `said`: what the service said of
    /// it. `None`: it is something else.
    pub fn of(code: Option<u16>, said: &str) -> Option<Meant> {
        let said = said.to_lowercase();
        let names = |words: &[&str]| words.iter().any(|word| said.contains(word));
        let is_about_a_model = said.contains("model");
        if takes_no_pictures(&said) {
            return Some(Meant::Pictures);
        }
        if names(&ROOM) {
            return Some(Meant::Room);
        }
        if names(&MONEY) {
            return Some(Meant::Money);
        }
        if names(&MODEL) || is_about_a_model && names(&IS_NOT_THERE) {
            return Some(Meant::Model);
        }
        if names(&KEY) {
            return Some(Meant::Key);
        }
        if names(&LIMIT) {
            return Some(Meant::Limit);
        }
        if names(&BUSY) {
            return Some(Meant::Busy);
        }
        match code? {
            401 => Some(Meant::Key),
            402 => Some(Meant::Money),
            // Any other is about a country, or comes from a network in between.
            403 if names(&["key", "permission", "auth", "token"]) => Some(Meant::Key),
            404 if is_about_a_model => Some(Meant::Model),
            404 | 405 => Some(Meant::Address),
            429 => Some(Meant::Limit),
            500..=599 => Some(Meant::Busy),
            _ => None,
        }
    }

    /// Whether another model could do it.
    pub fn is_about_the_model(self) -> bool {
        matches!(self, Meant::Model | Meant::Pictures | Meant::Room | Meant::Address)
    }

    /// What the user hears of it. `model`: the one that was asked.
    pub fn trouble(self, provider: &Provider, model: &str, choose_in: Where) -> Trouble {
        let Provider { id, name: of, .. } = *provider;
        let model = prefix(model, MAX_MODEL).to_owned();
        match self {
            Meant::Key => provider.bad_key(),
            Meant::Money => Trouble::NoMoney { of },
            Meant::Limit => Trouble::NoMore { of, wait: None },
            // Where everybody finds somebody, the address is right.
            Meant::Model | Meant::Address => Trouble::NoModel {
                of,
                id,
                model,
                choose_in,
            },
            Meant::Pictures => Trouble::Blind { id, model, choose_in },
            Meant::Room => Trouble::NoRoom { id, model, choose_in },
            Meant::Busy => Trouble::Busy { of },
        }
    }
}

/// None at all: that one is too large, or of another kind, is something else.
fn takes_no_pictures(said: &str) -> bool {
    let names = |words: &[&str]| words.iter().any(|word| said.contains(word));
    let pictures = ["image", "multimodal", "support vision", "vision is", "vision input"];
    let about_pictures = names(&pictures) && !names(&["format", "media type", "mime"]);
    let none = [
        "not support",
        "n't support",
        "that support",
        "not a multimodal",
        "is missing data",
        "at most 0 ",
        "unknown variant",
    ];
    about_pictures && names(&none) || said.contains("content must be a string")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In their words, or in such words.
    #[test]
    fn what_a_service_says_tells_what_is_the_matter() {
        for (code, said, meant) in [
            (
                401,
                "Incorrect API key provided: [redacted]. You can find your API key at … (invalid_api_key)",
                Meant::Key,
            ),
            (
                400,
                "Incorrect API key provided. You can obtain an API key from …",
                Meant::Key,
            ),
            (
                400,
                "API key not valid. Please pass a valid API key. (INVALID_ARGUMENT)",
                Meant::Key,
            ),
            (401, r#"{"detail":"Unauthorized"}"#, Meant::Key),
            (403, "This API key has insufficient permissions", Meant::Key),
            (
                429,
                "You exceeded your current quota, please check your plan and billing details. (insufficient_quota)",
                Meant::Money,
            ),
            (402, "Insufficient Balance", Meant::Money),
            (
                402,
                "This request requires more credits, or fewer max_tokens.",
                Meant::Money,
            ),
            (
                400,
                "Your credit balance is too low to access the Anthropic API.",
                Meant::Money,
            ),
            (
                429,
                "Your account is suspended due to insufficient balance (exceeded_current_quota_error)",
                Meant::Money,
            ),
            (
                429,
                "You exceeded your current quota, please check your plan and billing details. (RESOURCE_EXHAUSTED)",
                Meant::Limit,
            ),
            (
                429,
                "Rate limit reached for requests (rate_limit_exceeded)",
                Meant::Limit,
            ),
            (429, "slow down", Meant::Limit),
            (
                404,
                "The model `gpt-x` does not exist or you do not have access to it. (model_not_found)",
                Meant::Model,
            ),
            (
                404,
                "models/gemini-x is not found for API version v1beta (NOT_FOUND)",
                Meant::Model,
            ),
            (404, r#"model "qwen9" not found, try pulling it first"#, Meant::Model),
            (404, "No endpoints found for some/model.", Meant::Model),
            (403, "Project `p` does not have access to model `gpt-x`", Meant::Model),
            (400, "Unknown Model, please check the model code. (1211)", Meant::Model),
            (404, "No endpoints found that support image input", Meant::Pictures),
            (
                400,
                "messages[1]: unknown variant `image_url`, expected `text`",
                Meant::Pictures,
            ),
            (
                400,
                "At most 0 image(s) may be provided in one prompt.",
                Meant::Pictures,
            ),
            (
                500,
                "image input is not supported - hint: you may need the mmproj",
                Meant::Pictures,
            ),
            (400, "messages[1].content must be a string", Meant::Pictures),
            (
                500,
                "this model is missing data required for image input",
                Meant::Pictures,
            ),
            (
                400,
                "This model's maximum context length is 4096 tokens. However, you requested 9000 tokens.",
                Meant::Room,
            ),
            (
                400,
                "the request exceeds the available context size, try increasing it (exceed_context_size_error)",
                Meant::Room,
            ),
            (
                400,
                "Please reduce the length of the messages. (context_length_exceeded)",
                Meant::Room,
            ),
            (400, "prompt is too long: 215000 tokens > 200000 maximum", Meant::Room),
            (404, "404 page not found", Meant::Address),
            (405, "Method Not Allowed", Meant::Address),
            (529, "Overloaded (overloaded_error)", Meant::Busy),
            (502, "<html>Bad Gateway</html>", Meant::Busy),
        ] {
            assert_eq!(Meant::of(Some(code), said), Some(meant), "{code} {said}");
        }
    }

    /// An error in the middle of a reply has none.
    #[test]
    fn without_a_number_only_the_words_count() {
        for (said, meant) in [
            ("rate_limit_error", Some(Meant::Limit)),
            ("overloaded_error", Some(Meant::Busy)),
            ("insufficient_quota", Some(Meant::Money)),
            ("went wrong", None),
            ("", None),
        ] {
            assert_eq!(Meant::of(None, said), meant, "{said}");
        }
    }

    #[test]
    fn anything_else_is_said_as_it_is() {
        for (code, said) in [
            (400, "max_tokens is too large"),
            (400, "Image format is not supported: image/webp"),
            (400, "Unknown parameter: 'temperature' with this model"),
            (403, "Country, region, or territory not supported"),
            (413, "Payload Too Large"),
        ] {
            assert_eq!(Meant::of(Some(code), said), None, "{code} {said}");
        }
    }
}
