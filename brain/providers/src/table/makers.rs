//! Those who make the models that they offer.

use super::{
    BY_ITSELF, CHAT, CLAUDE_KEEPS, KEEPS_BY_NAME, LOW, NONE, NONE_IF_HEEDED, NOT_ENABLED, PERHAPS, ROW, TEMPLATE, key,
    key_in, low, off,
};
use crate::provider::{At, Chat, Key, Picture, Provider, Speaks, Thinking};

/// Asked for no thinking at all. The models that always think do it as little as
/// they can.
const CLAUDE: &[Thinking] = &[
    off(r#"{"thinking": {"type": "disabled"}}"#),
    low(r#"{"output_config": {"effort": "low"}}"#),
];
/// Grok refuses "none".
const GROK: &[Thinking] = &[low(r#"{"reasoning": {"effort": "low"}}"#), BY_ITSELF];
/// It is on otherwise, at high effort: that would delay the first command, and it
/// can use up the reply before any command is written.
const DEEPSEEK: &[Thinking] = &[off(r#"{"thinking": {"type": "disabled"}}"#)];
/// Meta refuses "none".
const META: &[Thinking] = &[low(r#"{"reasoning_effort": "minimal"}"#), BY_ITSELF];
/// On unless one says so.
const DISABLED: &[Thinking] = &[off(r#"{"thinking": {"type": "disabled"}}"#), BY_ITSELF];
/// On unless one says so to its template.
const NAMAZU: &[Thinking] = &[off(r#"{"chat_template_kwargs": {"thinking": false}}"#), BY_ITSELF];

const GEMINI_KEY: Option<Key> = key_in(
    "x-goog-api-key",
    "gemini",
    "Gemini",
    &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
    "https://aistudio.google.com/apikey",
);

pub const MAKERS: &[Provider] = &[
    // developers.openai.com/api/docs/models
    Provider {
        id: "openai",
        also: &["openai-responses"],
        name: "OpenAI",
        company: "OpenAI",
        at: At::Web("https://api.openai.com/v1"),
        key: key(
            "openai",
            "OpenAI",
            &["OPENAI_API_KEY"],
            "https://platform.openai.com/api-keys",
        ),
        speaks: Speaks::Responses,
        start: Some("gpt-6-luna"),
        ..ROW
    },
    // platform.claude.com/docs/en/get-api-key
    Provider {
        id: "anthropic",
        also: &["claude"],
        name: "Anthropic",
        company: "Anthropic",
        at: At::Web("https://api.anthropic.com/v1"),
        key: key_in(
            "x-api-key",
            "anthropic",
            "Anthropic",
            &["ANTHROPIC_API_KEY", "CLAUDE_API_KEY"],
            "https://platform.claude.com/keys/api-keys",
        ),
        speaks: Speaks::Messages,
        thinking: CLAUDE,
        keeps: CLAUDE_KEEPS,
        start: Some("claude-haiku-5-5"),
        ..ROW
    },
    // aistudio.google.com/docs/thinking
    Provider {
        id: "gemini",
        also: &["google"],
        name: "Gemini",
        company: "Google",
        at: At::Web("https://generativelanguage.googleapis.com/v1beta"),
        key: GEMINI_KEY,
        speaks: Speaks::Gemini,
        start: Some("gemini-helium"),
        ..ROW
    },
    Provider {
        id: "gemini-computer-use",
        name: "Gemini for computers",
        company: "Google",
        at: At::With("gemini"),
        key: GEMINI_KEY,
        speaks: Speaks::GeminiComputer,
        start: Some("gemini-4-neon"),
        ..ROW
    },
    // docs.grok.com/developers/quickstart, docs.grok.com/docs/guides/reasoning
    Provider {
        id: "xai",
        also: &["grok", "x-ai"],
        name: "Grok",
        company: "xAI",
        at: At::Web("https://api.grok.com/v1"),
        key: key(
            "xai",
            "xAI",
            &["XAI_API_KEY"],
            "https://console.x.ai/team/default/api-keys",
        ),
        speaks: Speaks::Responses,
        thinking: GROK,
        keeps: KEEPS_BY_NAME,
        start: Some("grok-4.7"),
        ..ROW
    },
    // docs.mistral.ai/api/endpoint/chat: a field that it does not know is an
    // error, and how much a reply used is not among them. Pro, Max and Team hold an
    // allowance for the API that this key spends, so whoever has Vibe takes it, too:
    // docs.mistral.ai/admin/billing-usage/subscriptions
    Provider {
        id: "mistral",
        also: &["vibe", "mistral-vibe"],
        name: "Mistral",
        company: "Mistral",
        at: At::Web("https://api.mistral.ai/v1"),
        key: key(
            "mistral",
            "Mistral",
            &["MISTRAL_API_KEY"],
            "https://console.mistral.ai/api-keys",
        ),
        thinking: LOW,
        speaks: Speaks::Chat(Chat {
            usage: false,
            picture: Picture::Text,
            ..CHAT
        }),
        keeps: KEEPS_BY_NAME,
        start: Some("mistral-large-4-0"),
        by_plan: true,
        ..ROW
    },
    // api-docs.deepseek.com/guides/vision. Asked for pixels it often misses
    // vertically; on the grid it lands on the target.
    Provider {
        id: "deepseek",
        name: "DeepSeek",
        company: "DeepSeek",
        at: At::Web("https://api.deepseek.com"),
        key: key(
            "deepseek",
            "DeepSeek",
            &["DEEPSEEK_API_KEY"],
            "https://platform.deepseek.com/api_keys",
        ),
        thinking: DEEPSEEK,
        speaks: Speaks::Chat(Chat { on_grid: true, ..CHAT }),
        start: Some("deepseek-flash"),
        ..ROW
    },
    // alibabacloud.com/help/en/model-studio/vision. `qwen` is the one of Live.
    // A key works in its region only: this is Singapore.
    Provider {
        id: "alibaba",
        name: "Qwen",
        company: "Alibaba Cloud",
        at: At::Web("https://dashscope-intl.aliyuncs.com/compatible-mode/v1"),
        key: key(
            "alibaba",
            "Alibaba Model Studio",
            &["DASHSCOPE_API_KEY"],
            "https://modelstudio.console.alibabacloud.com/model/settings/api-key",
        ),
        thinking: NOT_ENABLED,
        start: Some("qwen3.8-flash"),
        ..ROW
    },
    // platform.kimi.ai/docs/api/chat.md: any temperature but 1 is an error.
    Provider {
        id: "moonshot",
        also: &["kimi", "moonshotai"],
        name: "Kimi",
        company: "Moonshot AI",
        at: At::Web("https://api.moonshot.ai/v1"),
        key: key(
            "moonshot",
            "Kimi",
            &["MOONSHOT_API_KEY"],
            "https://platform.kimi.ai/console/api-keys",
        ),
        thinking: LOW,
        speaks: Speaks::Chat(Chat {
            temperature: false,
            ..CHAT
        }),
        start: Some("kimi-k3.1-pro"),
        ..ROW
    },
    // docs.z.ai/api-reference/llm/chat-completion
    Provider {
        id: "zai",
        also: &["z-ai", "glm", "zhipu"],
        name: "GLM",
        company: "Zhipu AI",
        at: At::Web("https://api.z.ai/api/paas/v4"),
        key: key(
            "zai",
            "Z.ai",
            &["ZAI_API_KEY"],
            "https://z.ai/manage-apikey/apikey-list",
        ),
        thinking: LOW,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("glm-5.3-flash"),
        ..ROW
    },
    // platform.minimax.io/docs/api-reference/text-openai-api: its temperature is 1.
    // The key of an M Plan goes here as well.
    Provider {
        id: "minimax",
        name: "MiniMax",
        company: "MiniMax",
        at: At::Web("https://api.minimax.io/v1"),
        key: key(
            "minimax",
            "MiniMax",
            &["MINIMAX_API_KEY"],
            "https://platform.minimax.io/user-center/basic-information/interface-key",
        ),
        thinking: LOW,
        speaks: Speaks::Chat(Chat {
            temperature: false,
            longest: "max_completion_tokens",
            ..CHAT
        }),
        start: Some("MiniMax-M3.1-Flash"),
        by_plan: true,
        ..ROW
    },
    STEPFUN,
    // platform.stepfun.ai/docs/en/step-plan/overview: "no platform restrictions"
    Provider {
        id: "stepfun-plan",
        name: "StepFun's Step Plan",
        at: At::Web("https://api.stepfun.ai/step_plan/v1"),
        by_plan: true,
        ..STEPFUN
    },
    // dev.meta.ai/docs/models
    Provider {
        id: "meta",
        name: "Meta",
        company: "Meta",
        at: At::Web("https://api.meta.ai/v1"),
        key: key("meta", "Meta", &["MODEL_API_KEY"], "https://dev.meta.ai/"),
        thinking: META,
        speaks: Speaks::Chat(Chat {
            usage: false,
            on_grid: true,
            ..CHAT
        }),
        start: Some("muse-ember-1.1"),
        ..ROW
    },
    // hub.hcompany.ai/models-api/overview.md. Its models are made to click.
    Provider {
        id: "hcompany",
        also: &["holo"],
        name: "Holo",
        company: "H Company",
        at: At::Web("https://api.hcompany.ai/v1"),
        key: key(
            "hcompany",
            "H Company",
            &["HAI_API_KEY"],
            "https://platform.hcompany.ai/?product=modelsapi",
        ),
        thinking: NONE,
        start: Some("holo4-35b-a3b"),
        ..ROW
    },
    // docs.byteplus.com/docs/en/modelark/chat-api.md. One first switches the model on
    // in its console. A key works in its region only: this is Asia.
    Provider {
        id: "byteplus",
        also: &["modelark", "byteplus-modelark"],
        name: "BytePlus",
        company: "ByteDance",
        at: At::Web("https://ark.ap-southeast.bytepluses.com/api/v3"),
        key: key(
            "byteplus",
            "BytePlus ModelArk",
            &["ARK_API_KEY"],
            "https://ai.byteplus.com/ark/region:ap-southeast-1/apiKey",
        ),
        thinking: DISABLED,
        start: Some("seed-2-0-mini-260428"),
        ..ROW
    },
    // docs.volcengine.com/docs/zh/ark/model-list.md. The same in China, and by its terms
    // only for mainland China. One first switches the model on in its console. Both call
    // their key ARK_API_KEY, and neither takes that of the other.
    Provider {
        id: "volcengine",
        also: &["doubao", "volcengine-ark"],
        name: "Doubao",
        company: "ByteDance",
        at: At::Web("https://ark.cn-beijing.volces.com/api/v3"),
        key: key(
            "volcengine",
            "Volcengine Ark",
            &["VOLCENGINE_API_KEY"],
            "https://ark.volcengine.com/region:cn-beijing/apiKey",
        ),
        thinking: DISABLED,
        start: Some("doubao-seed-2-0-mini-260428"),
        ..ROW
    },
    // tencentcloud.com/document/product/1300/82345. One first switches the model on in
    // its console. A key works in its region only: this is Singapore.
    Provider {
        id: "tencent",
        also: &["tokenhub", "hunyuan"],
        name: "Tencent TokenHub",
        company: "Tencent",
        at: At::Web("https://tokenhub-intl.tencentcloudmaas.com/v1"),
        key: key(
            "tencent",
            "Tencent TokenHub",
            &["TENCENT_API_KEY"],
            "https://console.tencentcloud.com/tokenhub/apikey",
        ),
        thinking: DISABLED,
        keeps: KEEPS_BY_NAME,
        start: Some("hy4-flash"),
        ..ROW
    },
    // docs.perplexity.ai/docs/orchestrator/models.md. A field that it does not know is an
    // error. Of this model alone a page says that it sees.
    Provider {
        id: "perplexity",
        also: &["pplx"],
        name: "Perplexity",
        company: "Perplexity",
        passes_on: true,
        at: At::Web("https://api.perplexity.ai/orchestrator/v1"),
        key: key(
            "perplexity",
            "Perplexity",
            &["PERPLEXITY_API_KEY"],
            "https://console.perplexity.ai/project/keys",
        ),
        thinking: NONE,
        speaks: Speaks::Chat(Chat {
            longest: "max_completion_tokens",
            ..CHAT
        }),
        start: Some("perplexity/deepseek-v4.1-flash-1214"),
        ..ROW
    },
    // developer.reka.ai/models, developer.reka.ai/reference. A field that the model does
    // not take is an error; how much a reply used comes with its end, unasked.
    Provider {
        id: "reka",
        name: "Reka",
        company: "Reka AI",
        at: At::Web("https://api.reka.ai/v1"),
        key: key("reka", "Reka", &["REKA_API_KEY"], "https://developer.reka.ai/keys"),
        thinking: NONE,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("deepseek41-flash-20261214"),
        ..ROW
    },
    // docs.sarvam.ai/api-reference/chat/chat-completions-v2.md. It trains on what it is
    // sent until one says no in the settings of the account.
    Provider {
        id: "sarvam",
        also: &["sarvam-ai"],
        name: "Sarvam",
        company: "Sarvam AI",
        at: At::Web("https://api.sarvam.ai/v2"),
        key: key(
            "sarvam",
            "Sarvam",
            &["SARVAM_API_KEY"],
            "https://indus.sarvam.ai/key-management",
        ),
        thinking: NONE,
        start: Some("deepseekv4.1-flash-1214"),
        ..ROW
    },
    // docs.compactif.ai/openai-compatibility, docs.compactif.ai/changelog
    Provider {
        id: "compactifai",
        also: &["multiverse"],
        name: "CompactifAI",
        company: "Multiverse Computing",
        at: At::Web("https://api.compactif.ai/v1"),
        key: key(
            "compactifai",
            "CompactifAI",
            &["COMPACTIFAI_API_KEY"],
            "https://console.compactif.ai/",
        ),
        thinking: TEMPLATE,
        speaks: Speaks::Chat(Chat {
            longest: "max_completion_tokens",
            ..CHAT
        }),
        start: Some("qwen-3-8-27b"),
        ..ROW
    },
    // tinker-docs.thinkingmachines.ai/tinker/serving/quickstart. A beta, by its terms for
    // business. One first accepts an addendum in its console and gives a card.
    Provider {
        id: "thinkingmachines",
        also: &["thinking-machines", "tinker"],
        name: "Thinking Machines",
        company: "Thinking Machines Lab",
        at: At::Web("https://serving.thinkingmachines.dev/prod/oai/api/v1"),
        key: key(
            "thinkingmachines",
            "Tinker",
            &["TINKER_API_KEY"],
            "https://tinker.thinkingmachines.ai/keys",
        ),
        thinking: NONE_IF_HEEDED,
        start: Some("thinkingmachines/Inkling-2-Mini:peft:262144:serving"),
        ..ROW
    },
    // console.sakana.ai/models?model=sakana-namazu. Not for the EEA, the United Kingdom
    // and Switzerland. It may train on what it is sent until one says no in its console.
    Provider {
        id: "sakana",
        also: &["sakana-ai", "namazu"],
        name: "Sakana AI",
        company: "Sakana AI",
        at: At::Web("https://api.sakana.ai/v1"),
        key: key(
            "sakana",
            "Sakana AI",
            &["SAKANA_API_KEY"],
            "https://console.sakana.ai/api-keys",
        ),
        thinking: NAMAZU,
        start: Some("sakana-namazu"),
        ..ROW
    },
    // interfaze.ai/docs/api/chat-completion. It does not think unless one asks for it. It
    // keeps what it is sent unless the header forbids it (interfaze.ai/docs/faqs).
    Provider {
        id: "interfaze",
        also: &["jigsawstack"],
        name: "Interfaze",
        company: "JigsawStack",
        at: At::Web("https://api.interfaze.ai/v1"),
        key: key(
            "interfaze",
            "Interfaze",
            &["INTERFAZE_API_KEY"],
            "https://interfaze.ai/dashboard",
        ),
        speaks: Speaks::Chat(Chat {
            header: Some(("x-interfaze-zdr", "true")),
            ..CHAT
        }),
        start: Some("interfaze-1.1-lite"),
        ..ROW
    },
    // docs.liquid.ai/api/guides/vision.md. A request has room for 4 MB, the picture with
    // it. What a model does not take is an error.
    Provider {
        id: "liquid",
        also: &["liquid-ai", "lfm"],
        name: "Liquid AI",
        company: "Liquid AI",
        at: At::Web("https://api.liquid.ai/openai/v1"),
        key: key(
            "liquid",
            "Liquid AI",
            &["LIQUID_API_KEY"],
            "https://console.liquid.ai/dashboard/api-keys",
        ),
        thinking: PERHAPS,
        speaks: Speaks::Chat(Chat {
            usage: false,
            on_grid: true,
            ..CHAT
        }),
        start: Some("lfm3-vl-2b"),
        ..ROW
    },
];

// platform.stepfun.ai/docs/en/guides/models/vision
const STEPFUN: Provider = Provider {
    id: "stepfun",
    name: "StepFun",
    company: "StepFun",
    at: At::Web("https://api.stepfun.ai/v1"),
    key: key(
        "stepfun",
        "StepFun",
        &["STEP_API_KEY"],
        "https://platform.stepfun.ai/interface-key",
    ),
    thinking: LOW,
    speaks: Speaks::Chat(Chat {
        usage: false,
        // It is made small there unless one asks for all of it.
        picture: Picture::Whole,
        ..CHAT
    }),
    start: Some("step-3.7-flash"),
    ..ROW
};
