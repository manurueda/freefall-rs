//! Those who run or pass on the models of others.

use super::{
    BY_ITSELF, CHAT, CLAUDE_KEEPS, KEEPS_BY_NAME, LOW, NONE, NOT_ENABLED, PERHAPS, ROW, TEMPLATE, asked, key, key_in,
    low, off,
};
use crate::provider::{At, Chat, Keeps, Provider, Speaks, Thinking};

/// Some models refuse to be without ("Reasoning is mandatory"): the lowest effort
/// is one that all of them take.
const OPENROUTER: &[Thinking] = &[
    off(r#"{"reasoning": {"enabled": false}}"#),
    low(r#"{"reasoning": {"effort": "low", "exclude": true}}"#),
];
/// The three that OpenAI's models know, for one whose name does not say which it is.
const OPENAI: &[Thinking] = &[
    off(r#"{"reasoning": {"effort": "none"}}"#),
    low(r#"{"reasoning": {"effort": "low"}}"#),
    BY_ITSELF,
];
const BEDROCK: &[Thinking] = &[
    off(r#"{"reasoning_effort": "none"}"#),
    low(r#"{"reasoning_effort": "low"}"#),
    BY_ITSELF,
];
/// Of its models some take the one and some the other.
const TOGETHER: &[Thinking] = &[
    off(r#"{"reasoning": {"enabled": false}, "chat_template_kwargs": {"enable_thinking": false}}"#),
    BY_ITSELF,
];
/// It puts a prompt of its own before ours unless one asks it not to.
const VENICE: &[Thinking] = &[low(r#"{"venice_parameters": {"include_venice_system_prompt": false}}"#)];

pub const HOSTS: &[Provider] = &[
    // openrouter.ai/docs/api/reference/authentication
    Provider {
        id: "openrouter",
        name: "OpenRouter",
        company: "OpenRouter",
        passes_on: true,
        at: At::Web("https://openrouter.ai/api/v1"),
        key: key(
            "openrouter",
            "OpenRouter",
            &["OPENROUTER_API_KEY"],
            "https://openrouter.ai/keys",
        ),
        thinking: OPENROUTER,
        speaks: Speaks::Chat(Chat {
            header: Some(("x-openrouter-title", "Dardo")),
            ..CHAT
        }),
        keeps: CLAUDE_KEEPS,
        start: Some("anthropic/claude-haiku-5.5"),
        ..ROW
    },
    // vercel.com/docs/ai-gateway/authentication-and-byok
    Provider {
        id: "vercel",
        name: "Vercel AI Gateway",
        company: "Vercel",
        passes_on: true,
        at: At::Web("https://ai-gateway.vercel.sh/v1"),
        key: key(
            "vercel",
            "Vercel AI Gateway",
            &["AI_GATEWAY_API_KEY"],
            "https://vercel.com/d?to=%2F%5Bteam%5D%2F%7E%2Fai-gateway%2Fapi-keys&title=AI+Gateway+API+Keys",
        ),
        keeps: asked(r#"{"providerOptions": {"gateway": {"caching": "auto"}}}"#, ""),
        start: Some("anthropic/claude-haiku-5.5"),
        ..ROW
    },
    // docs.aws.amazon.com/bedrock/latest/userguide/inference-chat-completions.html
    Provider {
        id: "bedrock",
        also: &["amazon", "aws"],
        name: "Amazon Bedrock",
        company: "Amazon",
        at: At::Theirs("https://bedrock-runtime.<region>.amazonaws.com/openai/v1"),
        key: key(
            "bedrock",
            "Amazon Bedrock",
            &["AWS_BEARER_TOKEN_BEDROCK"],
            "https://console.aws.amazon.com/bedrock/home#/api-keys/long-term/create",
        ),
        thinking: BEDROCK,
        speaks: Speaks::Chat(Chat {
            temperature: false,
            longest: "max_completion_tokens",
            ..CHAT
        }),
        start: Some("global.openai.gpt-6-luna"),
        ..ROW
    },
    // learn.microsoft.com/en-us/azure/ai-foundry/openai/api-version-lifecycle. The
    // model is the name that the user gave to it there.
    Provider {
        id: "azure",
        also: &["foundry"],
        name: "Microsoft Foundry",
        company: "Microsoft",
        at: At::Theirs("https://<resource>.openai.azure.com/openai/v1"),
        key: key_in(
            "api-key",
            "azure",
            "Azure OpenAI",
            &["AZURE_OPENAI_API_KEY"],
            "https://learn.microsoft.com/en-us/azure/ai-foundry/openai/how-to/create-resource",
        ),
        speaks: Speaks::Responses,
        thinking: OPENAI,
        ..ROW
    },
    // docs.cloud.google.com/vertex-ai/generative-ai/docs/start/express-mode/overview
    Provider {
        id: "vertex",
        name: "Google Vertex AI",
        company: "Google",
        at: At::Web("https://aiplatform.googleapis.com/v1/publishers/google"),
        key: key_in(
            "x-goog-api-key",
            "vertex",
            "Vertex AI",
            &["GOOGLE_API_KEY"],
            "https://console.cloud.google.com/expressmode",
        ),
        speaks: Speaks::Gemini,
        start: Some("gemini-3-flash-preview"),
        ..ROW
    },
    // inference-docs.cerebras.ai/capabilities/image-inputs.md
    Provider {
        id: "cerebras",
        name: "Cerebras",
        company: "Cerebras",
        at: At::Web("https://api.cerebras.ai/v1"),
        key: key(
            "cerebras",
            "Cerebras",
            &["CEREBRAS_API_KEY"],
            "https://cloud.cerebras.ai",
        ),
        thinking: NONE,
        keeps: Keeps::Nothing,
        start: Some("qwen-3.8-27b"),
        ..ROW
    },
    // console.groq.com/docs/vision
    Provider {
        id: "groq",
        name: "Groq",
        company: "Groq",
        at: At::Web("https://api.groq.com/openai/v1"),
        key: key("groq", "Groq", &["GROQ_API_KEY"], "https://console.groq.com/keys"),
        thinking: NONE,
        keeps: Keeps::Nothing,
        start: Some("qwen/qwen3.8-27b"),
        ..ROW
    },
    // docs.together.ai/docs/serverless/models.md
    Provider {
        id: "together",
        name: "Together AI",
        company: "Together AI",
        at: At::Web("https://api.together.ai/v1"),
        key: key(
            "together",
            "Together AI",
            &["TOGETHER_API_KEY"],
            "https://api.together.ai/settings/projects/~current/api-keys",
        ),
        thinking: TOGETHER,
        keeps: Keeps::Nothing,
        start: Some("Qwen/Qwen3.5-9B"),
        ..ROW
    },
    // docs.fireworks.ai/guides/querying-vision-language-models
    Provider {
        id: "fireworks",
        name: "Fireworks",
        company: "Fireworks AI",
        at: At::Web("https://api.fireworks.ai/inference/v1"),
        key: key(
            "fireworks",
            "Fireworks",
            &["FIREWORKS_API_KEY"],
            "https://docs.fireworks.ai/getting-started/quickstart",
        ),
        thinking: LOW,
        keeps: KEEPS_BY_NAME,
        start: Some("accounts/fireworks/models/kimi-k3"),
        ..ROW
    },
    // huggingface.co/docs/inference-providers/tasks/chat-completion
    Provider {
        id: "huggingface",
        also: &["hf"],
        name: "Hugging Face",
        company: "Hugging Face",
        passes_on: true,
        at: At::Web("https://router.huggingface.co/v1"),
        key: key(
            "huggingface",
            "Hugging Face",
            &["HF_TOKEN"],
            "https://huggingface.co/settings/tokens/new?ownUserPermissions=inference.serverless.write&tokenType=fineGrained",
        ),
        thinking: NONE,
        start: Some("moonshotai/Kimi-K3"),
        ..ROW
    },
    // docs.api.nvidia.com/nim/reference: a field that it does not know is an error.
    Provider {
        id: "nvidia",
        name: "NVIDIA",
        company: "NVIDIA",
        at: At::Web("https://integrate.api.nvidia.com/v1"),
        key: key("nvidia", "NVIDIA", &["NVIDIA_API_KEY"], "https://build.nvidia.com"),
        thinking: NONE,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("nvidia/nemotron-3.5-super-vl-120b-a12b"),
        ..ROW
    },
    // developers.cloudflare.com/workers-ai/configuration/open-ai-compatibility. With the
    // same word they send a request to the same server, which still knows what came before.
    Provider {
        id: "cloudflare",
        name: "Cloudflare Workers AI",
        company: "Cloudflare",
        at: At::Theirs("https://api.cloudflare.com/client/v4/accounts/<account>/ai/v1"),
        key: key(
            "cloudflare",
            "Cloudflare",
            &["CLOUDFLARE_API_KEY"],
            "https://dash.cloudflare.com/?to=/:account/settings/api-tokens",
        ),
        thinking: LOW,
        speaks: Speaks::Chat(Chat {
            longest: "max_completion_tokens",
            header: Some(("x-session-affinity", "dardo")),
            ..CHAT
        }),
        start: Some("@cf/qwen/qwen3.8-27b"),
        ..ROW
    },
    // docs.sambanova.ai/docs/en/models/sambacloud-models.md: a field that it does
    // not know is an error.
    Provider {
        id: "sambanova",
        name: "SambaNova",
        company: "SambaNova",
        at: At::Web("https://api.sambanova.ai/v1"),
        key: key(
            "sambanova",
            "SambaNova",
            &["SAMBANOVA_API_KEY"],
            "https://cloud.sambanova.ai/apis",
        ),
        thinking: PERHAPS,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("MiniMax-M3.1-Flash"),
        ..ROW
    },
    // docs.deepinfra.com/chat/vision
    Provider {
        id: "deepinfra",
        name: "DeepInfra",
        company: "DeepInfra",
        at: At::Web("https://api.deepinfra.com/v1/openai"),
        key: key(
            "deepinfra",
            "DeepInfra",
            &["DEEPINFRA_API_KEY"],
            "https://deepinfra.com/dash/keys",
        ),
        thinking: NONE,
        start: Some("Qwen/Qwen3-VL-235B-A22B-Instruct"),
        ..ROW
    },
    // docs.siliconflow.com/en/api-reference/chat-completions/chat-completions.md
    Provider {
        id: "siliconflow",
        name: "SiliconFlow",
        company: "SiliconFlow",
        at: At::Web("https://api.siliconflow.com/v1"),
        key: key(
            "siliconflow",
            "SiliconFlow",
            &["SILICONFLOW_API_KEY"],
            "https://cloud.siliconflow.com/account/ak",
        ),
        thinking: NOT_ENABLED,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("zai-org/GLM-4.6V"),
        ..ROW
    },
    // docs.tokenfactory.nebius.com/api-reference/introduction.md
    Provider {
        id: "nebius",
        name: "Nebius",
        company: "Nebius",
        at: At::Web("https://api.tokenfactory.nebius.com/v1"),
        key: key(
            "nebius",
            "Nebius",
            &["NEBIUS_API_KEY"],
            "https://tokenfactory.nebius.com/project/api-keys",
        ),
        thinking: NONE,
        start: Some("nvidia/Nemotron-3.5-Super-VL"),
        ..ROW
    },
    // docs.novita.ai/guides/llm-vision.md
    Provider {
        id: "novita",
        name: "Novita",
        company: "Novita AI",
        at: At::Web("https://api.novita.ai/openai/v1"),
        key: key(
            "novita",
            "Novita",
            &["NOVITA_API_KEY"],
            "https://novita.ai/settings/key-management",
        ),
        thinking: PERHAPS,
        start: Some("zai-org/glm-4.5v"),
        ..ROW
    },
    // docs.venice.ai/guides/features/vision
    Provider {
        id: "venice",
        name: "Venice",
        company: "Venice",
        at: At::Web("https://api.venice.ai/api/v1"),
        key: key(
            "venice",
            "Venice",
            &["VENICE_API_KEY"],
            "https://venice.ai/settings/api",
        ),
        thinking: VENICE,
        speaks: Speaks::Chat(Chat {
            longest: "max_completion_tokens",
            ..CHAT
        }),
        start: Some("qwen3-vl-235b-a22b"),
        ..ROW
    },
    // docs.requesty.ai/quickstart.md
    Provider {
        id: "requesty",
        name: "Requesty",
        company: "Requesty",
        passes_on: true,
        at: At::Web("https://router.requesty.ai/v1"),
        key: key(
            "requesty",
            "Requesty",
            &["REQUESTY_API_KEY"],
            "https://app.requesty.ai/api-keys",
        ),
        thinking: PERHAPS,
        keeps: asked(r#"{"requesty": {"auto_cache": true}}"#, ""),
        start: Some("anthropic/claude-sonnet-5-6"),
        ..ROW
    },
    // creator.poe.com/docs/external-applications/openai-compatible-api: a key spends
    // the points of the plan.
    Provider {
        id: "poe",
        name: "Poe",
        company: "Poe",
        passes_on: true,
        at: At::Web("https://api.poe.com/v1"),
        key: key("poe", "Poe", &["POE_API_KEY"], "https://poe.com/api/keys"),
        thinking: PERHAPS,
        start: Some("Claude-Sonnet-4.6"),
        by_plan: true,
        ..ROW
    },
    // docs.nano-gpt.com/api-reference/endpoint/chat-completion.md: a key takes from the
    // plan what is in it.
    Provider {
        id: "nanogpt",
        also: &["nano-gpt"],
        name: "NanoGPT",
        company: "NanoGPT",
        passes_on: true,
        at: At::Web("https://api.nano-gpt.com/api/v1"),
        key: key(
            "nanogpt",
            "NanoGPT",
            &["NANOGPT_API_KEY"],
            "https://nano-gpt.com/api/keys",
        ),
        thinking: NONE,
        keeps: asked(r#"{"promptCaching": {"enabled": true, "ttl": "5m"}}"#, "claude"),
        start: Some("meta/muse-ember-1.1"),
        by_plan: true,
        ..ROW
    },
    // opencode.ai/docs/zen
    Provider {
        id: "opencode",
        also: &["opencode-zen"],
        name: "OpenCode Zen",
        company: "OpenCode",
        passes_on: true,
        at: At::Web("https://opencode.ai/inference/openai/v1"),
        key: key(
            "opencode",
            "OpenCode",
            &["OPENCODE_API_KEY"],
            "https://opencode.ai/console",
        ),
        thinking: PERHAPS,
        start: Some("qwen3.8-omni-flash"),
        ..ROW
    },
    // docs.parasail.io/parasail-docs/guides/multi-modal.md
    Provider {
        id: "parasail",
        name: "Parasail",
        company: "Parasail",
        at: At::Web("https://api.parasail.io/v1"),
        key: key(
            "parasail",
            "Parasail",
            &["PARASAIL_API_KEY"],
            "https://www.saas.parasail.io/keys",
        ),
        thinking: PERHAPS,
        start: Some("parasail-qwen25-vl-72b-instruct"),
        ..ROW
    },
    // chutes.ai/docs/inference/chat-completions
    Provider {
        id: "chutes",
        name: "Chutes",
        company: "Chutes",
        at: At::Web("https://llm.chutes.ai/v1"),
        key: key(
            "chutes",
            "Chutes",
            &["CHUTES_API_KEY"],
            "https://chutes.ai/account/access/",
        ),
        thinking: PERHAPS,
        start: Some("Qwen/Qwen3.6-27B-TEE"),
        ..ROW
    },
    // docs.ollama.com/cloud/faq.md: the plan at ollama.com, without an Ollama on this
    // computer.
    Provider {
        id: "ollama-cloud",
        name: "Ollama's cloud",
        company: "Ollama",
        at: At::Web("https://ollama.com/v1"),
        key: super::OLLAMA_KEY,
        thinking: NONE,
        start: Some("gemma4:31b"),
        by_plan: true,
        ..ROW
    },
    // docs.baseten.co/inference/model-apis/vision.md. With the same word they send a
    // request to the same server, which still knows what came before. A personal key ends
    // within 90 days.
    Provider {
        id: "baseten",
        name: "Baseten",
        company: "Baseten",
        at: At::Web("https://inference.baseten.co/v1"),
        key: key(
            "baseten",
            "Baseten",
            &["BASETEN_API_KEY"],
            "https://app.baseten.co/settings/api_keys",
        ),
        thinking: NONE,
        speaks: Speaks::Chat(Chat {
            header: Some(("x-session-affinity", "dardo")),
            ..CHAT
        }),
        start: Some("nvidia/NVIDIA-Nemotron-3.5-Super-VL-120B-A12B"),
        ..ROW
    },
    // docs.hetzner.com/ai/inference-api/api-usage/compatibility: a key has a cap for the
    // month, 10 euros unless one changes it.
    Provider {
        id: "hetzner",
        name: "Hetzner",
        company: "Hetzner",
        at: At::Web("https://inference.hetzner.com/v1"),
        key: key(
            "hetzner",
            "Hetzner",
            &["HETZNER_INFERENCE_TOKEN"],
            "https://console.hetzner.com/create/inference-token",
        ),
        thinking: NONE,
        start: Some("Qwen/Qwen4-35B-A3B"),
        ..ROW
    },
    // docs.berget.ai/models/capabilities, and berget.ai/terms: only for companies and the
    // self-employed. Its pages name no variable.
    Provider {
        id: "berget",
        name: "Berget AI",
        company: "Berget AI",
        at: At::Web("https://api.berget.ai/v1"),
        key: key("berget", "Berget AI", &["BERGET_API_KEY"], "https://console.berget.ai"),
        thinking: NONE,
        start: Some("google/gemma-4-31B-it"),
        ..ROW
    },
    // docs.regolo.ai/models/features/vision. Which of its models see is said only in
    // github.com/regolo-ai/opencode-configs.
    Provider {
        id: "regolo",
        also: &["regolo-ai"],
        name: "Regolo",
        company: "Seeweb",
        at: At::Web("https://api.regolo.ai/v1"),
        key: key("regolo", "Regolo", &["REGOLOAI_API_KEY"], "https://dashboard.regolo.ai"),
        thinking: NONE,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("mistral-small-4-119b"),
        ..ROW
    },
    // docs.nscale.com/docs/use-cases/chat.md. That the model sees is said by
    // www.nscale.com/services/ai-services.
    Provider {
        id: "nscale",
        name: "Nscale",
        company: "Nscale",
        at: At::Web("https://inference.api.nscale.com/v1"),
        key: key(
            "nscale",
            "Nscale",
            &["NSCALE_SERVICE_TOKEN"],
            "https://docs.nscale.com/docs/manage/service-tokens",
        ),
        thinking: NONE,
        speaks: Speaks::Chat(Chat {
            longest: "max_completion_tokens",
            ..CHAT
        }),
        start: Some("Qwen/Qwen3.8-27B"),
        ..ROW
    },
    // docs.digitalocean.com/products/inference/how-to/use-multimodal-inference: a
    // temperature of 1 at most.
    Provider {
        id: "digitalocean",
        name: "DigitalOcean",
        company: "DigitalOcean",
        at: At::Web("https://inference.do-ai.run/v1"),
        key: key(
            "digitalocean",
            "DigitalOcean",
            &["MODEL_ACCESS_KEY"],
            "https://cloud.digitalocean.com/model-studio/manage-keys",
        ),
        thinking: NONE,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("nemotron-3.5-super-vl"),
        ..ROW
    },
    // docs.crusoe.ai/serverless-inference.md, and for the pictures
    // www.crusoe.ai/models/gemma-4-31b-it. How to think less is not said.
    Provider {
        id: "crusoe",
        name: "Crusoe",
        company: "Crusoe",
        at: At::Web("https://api.inference.crusoecloud.com/v1"),
        key: key(
            "crusoe",
            "Crusoe",
            &["CRUSOE_API_KEY"],
            "https://console.crusoecloud.com/security/inference-api-keys",
        ),
        thinking: PERHAPS,
        start: Some("google/gemma-4-31b-it"),
        ..ROW
    },
    // docs.coreweave.com/products/inference/serverless/multimodal.md. It was W&B Inference
    // until lately, and its address still says so.
    Provider {
        id: "coreweave",
        also: &["wandb"],
        name: "CoreWeave",
        company: "CoreWeave",
        at: At::Web("https://api.inference.wandb.ai/v1"),
        key: key(
            "coreweave",
            "CoreWeave",
            &["FORGE_API_KEY"],
            "https://forge.coreweave.com/settings",
        ),
        thinking: TEMPLATE,
        speaks: Speaks::Chat(Chat {
            longest: "max_completion_tokens",
            ..CHAT
        }),
        start: Some("Qwen/Qwen4-35B-A3B"),
        ..ROW
    },
    // docs.inference.net/inference/vision.md. Its terms forbid a robot that asks more
    // often than a person could.
    Provider {
        id: "inference-net",
        also: &["inferencenet", "inference.net"],
        name: "Inference.net",
        company: "Inference.net",
        at: At::Web("https://api.inference.net/v1"),
        key: key(
            "inference-net",
            "Inference.net",
            &["INFERENCE_API_KEY"],
            "https://inference.net/dashboard/api-keys",
        ),
        thinking: NONE,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("deepseek-v4.1-flash-1214"),
        ..ROW
    },
    // featherless.ai/docs/vision: with credit, by use. Its flat plan is only for chats by
    // hand.
    Provider {
        id: "featherless",
        name: "Featherless",
        company: "Featherless AI",
        at: At::Web("https://api.featherless.ai/v1"),
        key: key(
            "featherless",
            "Featherless",
            &["FEATHERLESS_API_KEY"],
            "https://featherless.ai/account/api-keys",
        ),
        thinking: TEMPLATE,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("google/gemma-4-26B-A4B-it"),
        ..ROW
    },
    // docs.lyceum.technology/docs/inference/serverless.md: only for companies. Its pages
    // name no variable.
    Provider {
        id: "lyceum",
        name: "Lyceum",
        company: "Lyceum",
        at: At::Web("https://api.lyceum.technology/openai/v1"),
        key: key(
            "lyceum",
            "Lyceum",
            &["LYCEUM_API_KEY"],
            "https://dashboard.lyceum.technology/inference",
        ),
        thinking: NONE,
        start: Some("deepseek/deepseek-v4.1-flash-1214"),
        ..ROW
    },
    // docs.evroc.com/products/think/supported-models.html
    Provider {
        id: "evroc",
        name: "evroc",
        company: "evroc",
        at: At::Web("https://models.think.evroc.com/v1"),
        key: key("evroc", "evroc", &["EVROC_API_KEY"], "https://cloud.evroc.com"),
        thinking: NONE,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("google/gemma-4-26B-A4B-it"),
        ..ROW
    },
    // docs.tinfoil.sh/guides/image-processing.md. Its makers would rather have a small
    // program of theirs in between, which checks the machine first.
    Provider {
        id: "tinfoil",
        name: "Tinfoil",
        company: "Tinfoil",
        at: At::Web("https://inference.tinfoil.sh/v1"),
        key: key("tinfoil", "Tinfoil", &["TINFOIL_API_KEY"], "https://tinfoil.sh"),
        thinking: NONE,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("gemma4-31b"),
        ..ROW
    },
    // friendli.ai/docs/examples/models/zai-glm-5-3-flash/overview.md: it cannot be off,
    // and it thinks the most when nothing is said.
    Provider {
        id: "friendli",
        also: &["friendliai"],
        name: "Friendli",
        company: "FriendliAI",
        at: At::Web("https://api.friendli.ai/serverless/v1"),
        key: key(
            "friendli",
            "Friendli",
            &["FRIENDLIAI_API_KEY"],
            "https://friendli.ai/suite/~/setting/keys",
        ),
        thinking: LOW,
        start: Some("zai-org/GLM-5.3-Flash"),
        ..ROW
    },
    // docs.near.ai/api-reference/chat/create-chat-completion.md
    Provider {
        id: "near-ai",
        also: &["nearai"],
        name: "NEAR AI",
        company: "NEAR AI",
        at: At::Web("https://cloud-api.near.ai/v1"),
        key: key("near-ai", "NEAR AI", &["NEARAI_API_KEY"], "https://cloud.near.ai"),
        thinking: PERHAPS,
        speaks: Speaks::Chat(Chat {
            longest: "max_completion_tokens",
            ..CHAT
        }),
        start: Some("Qwen/Qwen3-VL-30B-A3B-Instruct"),
        ..ROW
    },
    // api.pinference.ai/api/v1/models: this one does not think unless asked. The key needs
    // the permission "Inference".
    Provider {
        id: "prime-intellect",
        also: &["primeintellect"],
        name: "Prime Intellect",
        company: "Prime Intellect",
        at: At::Web("https://api.pinference.ai/api/v1"),
        key: key(
            "prime-intellect",
            "Prime Intellect",
            &["PRIME_API_KEY"],
            "https://app.primeintellect.ai/dashboard/tokens",
        ),
        thinking: PERHAPS,
        speaks: Speaks::Chat(Chat { usage: false, ..CHAT }),
        start: Some("qwen/qwen3.5-9b"),
        ..ROW
    },
    // github.com/scaleway/docs-content, pages/generative-apis: it sets up other agents
    // with this key. Two messages of the user one after the other are an error.
    Provider {
        id: "scaleway",
        name: "Scaleway",
        company: "Scaleway",
        at: At::Web("https://api.scaleway.ai/v1"),
        key: key(
            "scaleway",
            "Scaleway",
            &["SCW_SECRET_KEY"],
            "https://console.scaleway.com/iam/users",
        ),
        thinking: NONE,
        start: Some("mistral-small-3.2-24b-instruct-2506"),
        ..ROW
    },
    // qwen3-vl-30b-a3b.endpoints.kepler.ai.cloud.ovh.net/doc/readme. Its guide for a code
    // assistant (docs.ovhcloud.com) sets up another program with this key.
    Provider {
        id: "ovhcloud",
        also: &["ovh"],
        name: "OVHcloud",
        company: "OVHcloud",
        at: At::Web("https://oai.endpoints.kepler.ai.cloud.ovh.net/v1"),
        key: key(
            "ovhcloud",
            "OVHcloud",
            &["OVH_AI_ENDPOINTS_ACCESS_TOKEN"],
            "https://docs.ovhcloud.com/en/guides/public-cloud/ai-machine-learning/ai-endpoints-getting-started",
        ),
        thinking: NONE,
        start: Some("qwen3-vl-30b-a3b"),
        ..ROW
    },
    // docs.stackit.cloud/products/data-and-ai/ai-model-serving/basics/available-shared-models:
    // only for companies and public bodies. How to think less is not said.
    Provider {
        id: "stackit",
        name: "STACKIT",
        company: "STACKIT",
        at: At::Web("https://api.openai-compat.model-serving.eu01.onstackit.cloud/v1"),
        key: key(
            "stackit",
            "STACKIT",
            &["STACKIT_MODEL_SERVING_API_KEY"],
            "https://portal.stackit.cloud",
        ),
        thinking: PERHAPS,
        speaks: Speaks::Chat(Chat {
            usage: false,
            longest: "max_completion_tokens",
            ..CHAT
        }),
        start: Some("google/gemma-4-31B-it"),
        ..ROW
    },
    // api.vultrinference.com/docs/concepts/documents. A name that it does not know is
    // answered by another model, without an error.
    Provider {
        id: "vultr",
        name: "Vultr",
        company: "Vultr",
        at: At::Web("https://api.vultrinference.com/v1"),
        key: key(
            "vultr",
            "Vultr",
            &["VULTR_INFERENCE_API_KEY"],
            "https://console.vultr.com/inference/",
        ),
        thinking: NONE,
        speaks: Speaks::Chat(Chat {
            usage: false,
            longest: "max_completion_tokens",
            ..CHAT
        }),
        start: Some("qwen4-35b-a3b"),
        ..ROW
    },
    // dev.synthetic.new/docs/openai/chat-completions. synthetic.new/blog/subscriptions:
    // "we don't put any restrictions on how you use it". A name with `syn:` stays when
    // the model behind it changes.
    Provider {
        id: "synthetic",
        name: "Synthetic",
        company: "Synthetic",
        at: At::Web("https://api.synthetic.new/openai/v1"),
        key: key(
            "synthetic",
            "Synthetic",
            &["SYNTHETIC_API_KEY"],
            "https://dev.synthetic.new/docs/api/getting-started",
        ),
        thinking: LOW,
        start: Some("syn:small:vision"),
        by_plan: true,
        ..ROW
    },
    // abacus.ai/help/route-llm/chat-completions/image-analysis. Its list
    // (routellm.abacus.ai/v1/models) does not mark this model as one that thinks.
    Provider {
        id: "abacus",
        also: &["routellm", "chatllm"],
        name: "Abacus.AI",
        company: "Abacus.AI",
        passes_on: true,
        at: At::Web("https://routellm.abacus.ai/v1"),
        key: key(
            "abacus",
            "Abacus.AI",
            &["ABACUS_API_KEY"],
            "https://abacus.ai/app/route-llm-apis",
        ),
        thinking: PERHAPS,
        start: Some("claude-haiku-5-5"),
        by_plan: true,
        ..ROW
    },
    // info.mammouth.ai/docs/api-quick-start. Only info.mammouth.ai/docs/openclaw says
    // which models take pictures here: three, and this is the cheapest.
    Provider {
        id: "mammouth",
        name: "Mammouth",
        company: "Mammouth AI",
        passes_on: true,
        at: At::Web("https://api.mammouth.ai/v1"),
        key: key(
            "mammouth",
            "Mammouth",
            &["MAMMOUTH_API_KEY"],
            "https://mammouth.ai/app/account/settings/api",
        ),
        thinking: PERHAPS,
        start: Some("kimi-k2.5"),
        by_plan: true,
        ..ROW
    },
    // docs.aimlapi.com/api-references/text-models-llm/openai/gpt-6-luna.md, which names
    // no temperature.
    Provider {
        id: "aimlapi",
        also: &["ai-ml-api"],
        name: "AI/ML API",
        company: "AI/ML API",
        passes_on: true,
        at: At::Web("https://api.aimlapi.com/v1"),
        key: key(
            "aimlapi",
            "AI/ML API",
            &["AIMLAPI_API_KEY", "AIML_API_KEY"],
            "https://aimlapi.com/app/keys",
        ),
        thinking: NONE,
        speaks: Speaks::Chat(Chat {
            temperature: false,
            ..CHAT
        }),
        start: Some("openai/gpt-6-luna"),
        ..ROW
    },
    // docs.llmgateway.io/features/vision, docs.llmgateway.io/features/reasoning
    Provider {
        id: "llmgateway",
        also: &["llm-gateway"],
        name: "LLM Gateway",
        company: "LLM Gateway",
        passes_on: true,
        at: At::Web("https://api.llmgateway.io/v1"),
        key: key(
            "llmgateway",
            "LLM Gateway",
            &["LLM_GATEWAY_API_KEY"],
            "https://llmgateway.io/dashboard",
        ),
        thinking: NONE,
        start: Some("gpt-6-luna"),
        ..ROW
    },
    // www.edenai.co/docs/v3/llms/listing-models.md. For the same price OpenAI serves
    // this model there, too, but only Azure's is marked as one that keeps nothing
    // (api.edenai.run/v3/models?q=gpt-6-luna&view=endpoints).
    Provider {
        id: "edenai",
        also: &["eden-ai", "eden"],
        name: "Eden AI",
        company: "Eden AI",
        passes_on: true,
        at: At::Web("https://api.edenai.run/v3"),
        key: key("edenai", "Eden AI", &["EDEN_AI_API_KEY"], "https://app.edenai.run"),
        thinking: NONE,
        start: Some("azure/gpt-6-luna"),
        ..ROW
    },
    // docs.opper.ai/build/multimodal/vision-pdfs.md. Azure's keeps nothing, and a bare
    // `gpt-6-luna` is another model there, which only judges
    // (api.opper.ai/v3/models?q=luna).
    Provider {
        id: "opper",
        name: "Opper",
        company: "Opper",
        passes_on: true,
        at: At::Web("https://api.opper.ai/v3/compat"),
        key: key(
            "opper",
            "Opper",
            &["OPPER_API_KEY"],
            "https://platform.opper.ai/settings/api-keys",
        ),
        thinking: NONE,
        keeps: CLAUDE_KEEPS,
        start: Some("azure:global/gpt-6-luna"),
        ..ROW
    },
    // ngrok.com/docs/ai-gateway/guides/use-any-model-with-any-sdk.md. Its own samples
    // call a key AI_GATEWAY_API_KEY, which is Vercel's name.
    Provider {
        id: "ngrok-ai",
        also: &["ngrok"],
        name: "ngrok.ai",
        company: "ngrok",
        passes_on: true,
        at: At::Web("https://gateway.ngrok.ai/v1"),
        key: key(
            "ngrok-ai",
            "ngrok.ai",
            &["NGROK_AI_API_KEY"],
            "https://app.ngrok.ai/keys",
        ),
        thinking: NONE,
        start: Some("openai/gpt-6-luna"),
        ..ROW
    },
    // docs.orcarouter.ai/api-reference/chat/create-a-chat-completion.md: low is the
    // least that it names. Its list (api.orcarouter.ai/v1/models) names no temperature
    // for this model.
    Provider {
        id: "orcarouter",
        name: "OrcaRouter",
        company: "OrcaRouter",
        passes_on: true,
        at: At::Web("https://api.orcarouter.ai/v1"),
        key: key(
            "orcarouter",
            "OrcaRouter",
            &["ORCAROUTER_API_KEY"],
            "https://www.orcarouter.ai/console",
        ),
        thinking: LOW,
        speaks: Speaks::Chat(Chat {
            temperature: false,
            ..CHAT
        }),
        start: Some("openai/gpt-6-luna"),
        ..ROW
    },
    // docs.cortecs.ai/routing/reasoning.md. Its terms take only whoever uses it for
    // business (cortecs.ai/terms-and-conditions).
    Provider {
        id: "cortecs",
        name: "Cortecs",
        company: "Cortecs",
        passes_on: true,
        at: At::Web("https://api.cortecs.ai/v1"),
        key: key(
            "cortecs",
            "Cortecs",
            &["CORTECS_API_KEY"],
            "https://cortecs.ai/console/credentials",
        ),
        thinking: NONE,
        start: Some("gpt-6-luna"),
        ..ROW
    },
    // docs.merge.dev/merge-gateway/capabilities/multimodal/images: the cheaper of the
    // two in its samples. Whether openai/gpt-6-luna is there, its own pages do not
    // agree.
    Provider {
        id: "merge-gateway",
        also: &["merge"],
        name: "Merge Gateway",
        company: "Merge",
        passes_on: true,
        at: At::Web("https://api-gateway.merge.dev/v1"),
        key: key(
            "merge-gateway",
            "Merge Gateway",
            &["MERGE_GATEWAY_API_KEY"],
            "https://gateway.merge.dev/api-keys",
        ),
        thinking: NONE,
        start: Some("openai/gpt-5.1"),
        ..ROW
    },
    // docs.orq.ai/ai-gateway/features/multimodal.md. It keeps what is sent for 14 or 30
    // days (docs.orq.ai/ai-studio/organization/data-retention.md).
    Provider {
        id: "orq",
        also: &["orq-ai"],
        name: "Orq.ai",
        company: "Orq.ai",
        passes_on: true,
        at: At::Web("https://my.orq.ai/v3/router"),
        key: key(
            "orq",
            "Orq.ai",
            &["ORQ_API_KEY"],
            "https://docs.orq.ai/ai-gateway/configuration/api-keys",
        ),
        thinking: NONE,
        start: Some("openai/gpt-6-luna"),
        ..ROW
    },
];
