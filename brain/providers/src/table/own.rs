//! Servers that people run themselves, on this computer or on another. Most ask for
//! no key unless one sets it.

use super::{BY_ITSELF, NONE, NONE_IF_HEEDED, NOT_ENABLED, OLLAMA_KEY, PERHAPS, ROW, low};
use crate::provider::{At, Key, Provider, Speaks, Start, Thinking};

/// The key of any server of the user's. Whoever has two gives each its own, in
/// `[keys]`.
const ONE_FOR_ALL: Option<Key> = Some(Key {
    id: "openai-compatible",
    of: "OpenAI-compatible",
    variables: &["OPENAI_COMPATIBLE_API_KEY"],
    header: None,
    page: None,
});

/// Unsloth Studio always asks for one. One makes it in its settings, under API.
const UNSLOTH_KEY: Option<Key> = Some(Key {
    id: "unsloth",
    of: "Unsloth Studio",
    variables: &["UNSLOTH_STUDIO_AUTH_TOKEN"],
    header: None,
    page: None,
});

/// Said to the template of the model. Not everybody hands it on, not every model heeds
/// it, and nobody says so: hence the room to think all the same.
const TEMPLATE_IF_HEEDED: &[Thinking] = &[
    low(r#"{"chat_template_kwargs": {"enable_thinking": false}}"#),
    BY_ITSELF,
];
/// Its page names the field, and not what it takes.
const MLX_SERVE: &[Thinking] = &[low(r#"{"enable_thinking": false}"#), BY_ITSELF];

const SERVER: Provider = Provider {
    key: ONE_FOR_ALL,
    ..ROW
};

pub const OWN: &[Provider] = &[
    // docs.ollama.com/api/chat. What a model can is in its own list since 0.30.
    Provider {
        id: "ollama",
        name: "Ollama",
        at: At::Own {
            address: "http://localhost:11434/v1",
            start: Start::Command("ollama serve"),
        },
        key: OLLAMA_KEY,
        speaks: Speaks::Ollama,
        list: Some("/api/tags"),
        signs: &["library"],
        ..SERVER
    },
    // lmstudio.ai/docs/developer/openai-compat, and …/rest/list since 0.4. Its pages name
    // no way to think less here: people say that an effort of none does it since
    // November 2026, and before that nothing was said of it.
    Provider {
        id: "lmstudio",
        name: "LM Studio",
        at: At::Own {
            address: "http://localhost:1234/v1",
            start: Start::InItsWindow,
        },
        thinking: NONE_IF_HEEDED,
        list: Some("/api/v1/models"),
        ..SERVER
    },
    // docs.vllm.ai/en/latest/features/reasoning_outputs.html
    Provider {
        id: "vllm",
        name: "vLLM",
        at: At::Own {
            address: "http://localhost:8000/v1",
            start: Start::Command("vllm serve <model>"),
        },
        thinking: NONE,
        signs: &["vllm"],
        ..SERVER
    },
    // github.com/ggml-org/llama.cpp, tools/server/README.md. An older one listens
    // at 8080.
    Provider {
        id: "llama-cpp",
        also: &["llama.cpp", "llamacpp"],
        name: "llama.cpp",
        at: At::Own {
            address: "http://localhost:9931/v1",
            start: Start::Command("llama-server -m <model> --mmproj <its file for pictures>"),
        },
        thinking: NONE,
        signs: &["llamacpp"],
        ..SERVER
    },
    // docs.litellm.ai/docs/proxy/quick_start. It passes on to whom its owner says,
    // so nothing stays on the computer that it runs on.
    Provider {
        id: "litellm",
        name: "LiteLLM",
        passes_on: true,
        at: At::Own {
            address: "http://localhost:4000",
            start: Start::Command("litellm --model <model>"),
        },
        thinking: NONE,
        ..SERVER
    },
    // docs.jan.ai/desktop/api-server
    Provider {
        id: "jan",
        name: "Jan",
        at: At::Own {
            address: "http://127.0.0.1:1337/v1",
            start: Start::InItsWindow,
        },
        thinking: PERHAPS,
        // `remote` is a model of a service that the user connected there.
        signs: &["llama.cpp", "mlx", "remote"],
        ..SERVER
    },
    // localai.io/docs/start/quickstart, …/api/api-discovery for its list, and
    // …/models/model-configuration for how it thinks less
    Provider {
        id: "localai",
        name: "LocalAI",
        at: At::Own {
            address: "http://localhost:8080/v1",
            start: Start::Command("local-ai"),
        },
        thinking: TEMPLATE_IF_HEEDED,
        list: Some("/v1/models/capabilities"),
        ..SERVER
    },
    // docs.docker.com/ai/model-runner/api-reference
    Provider {
        id: "docker",
        name: "Docker Model Runner",
        at: At::Own {
            address: "http://localhost:12434/engines/v1",
            start: Start::Command("docker desktop enable model-runner --tcp 12434"),
        },
        thinking: PERHAPS,
        ..SERVER
    },
    // github.com/Blaizzy/mlx-vlm. It does not think unless one asks for it.
    Provider {
        id: "mlx-vlm",
        also: &["mlx"],
        name: "MLX-VLM",
        at: At::Own {
            address: "http://localhost:8080/v1",
            start: Start::Command("mlx_vlm.server --port 8080"),
        },
        ..SERVER
    },
    // lemonade-server.ai/docs/api/openai
    Provider {
        id: "lemonade",
        name: "Lemonade",
        at: At::Own {
            address: "http://localhost:13305/v1",
            start: Start::InItsWindow,
        },
        thinking: NOT_ENABLED,
        ..SERVER
    },
    // docs.magnitude.dev/api/overview.md. It listens while its app is open, or with
    // `magnitude serve`.
    Provider {
        id: "magnitude",
        name: "Magnitude",
        at: At::Own {
            address: "http://127.0.0.1:10100/inference/v1",
            start: Start::InItsWindow,
        },
        thinking: NONE,
        ..SERVER
    },
    // github.com/LostRuins/koboldcpp/wiki. It sees only with `--mmproj`.
    Provider {
        id: "koboldcpp",
        also: &["kobold-cpp", "kobold"],
        name: "KoboldCpp",
        at: At::Own {
            address: "http://localhost:5001/v1",
            start: Start::InItsWindow,
        },
        thinking: TEMPLATE_IF_HEEDED,
        ..SERVER
    },
    // unsloth.ai/docs/basics/api.md. It always asks for a key.
    Provider {
        id: "unsloth",
        also: &["unsloth-studio"],
        name: "Unsloth Studio",
        at: At::Own {
            address: "http://localhost:8888/v1",
            start: Start::Command("unsloth studio"),
        },
        key: UNSLOTH_KEY,
        thinking: NOT_ENABLED,
        ..SERVER
    },
    // developers.google.com/edge/litert-lm/cli/openai_server. Google's.
    Provider {
        id: "litert-lm",
        also: &["litert"],
        name: "LiteRT-LM",
        at: At::Own {
            address: "http://127.0.0.1:9379/v1",
            start: Start::Command("litert-lm serve"),
        },
        thinking: NONE,
        ..SERVER
    },
    // github.com/ddalcu/mlx-serve, docs/api.md. Macs.
    Provider {
        id: "mlx-serve",
        name: "mlx-serve",
        at: At::Own {
            address: "http://localhost:11234/v1",
            start: Start::Command("mlx-serve serve"),
        },
        thinking: MLX_SERVE,
        ..SERVER
    },
    // github.com/ROCm/FastFlowLM, docs/docs/instructions/server. Only for AMD's Ryzen AI.
    Provider {
        id: "fastflowlm",
        also: &["flm"],
        name: "FastFlowLM",
        at: At::Own {
            address: "http://127.0.0.1:52625/v1",
            start: Start::Command("flm serve <model>"),
        },
        thinking: NONE,
        ..SERVER
    },
    // docs.sglang.io/basic_usage/openai_api_vision.html
    Provider {
        id: "sglang",
        name: "SGLang",
        at: At::Own {
            address: "http://localhost:30000/v1",
            start: Start::Command("sglang serve --model-path <model>"),
        },
        thinking: NONE,
        ..SERVER
    },
    // inference.readthedocs.io/en/latest/user_guide/auth_system.html. It asks for a key
    // by itself since 3.0.
    Provider {
        id: "xinference",
        name: "Xinference",
        at: At::Own {
            address: "http://127.0.0.1:9997/v1",
            start: Start::Command("xinference-local --host 127.0.0.1 --port 9997"),
        },
        thinking: NOT_ENABLED,
        ..SERVER
    },
    // github.com/jundot/omlx. Macs. A model that does not see is not refused a picture:
    // it answers blind.
    Provider {
        id: "omlx",
        name: "oMLX",
        at: At::Own {
            address: "http://localhost:8000/v1",
            start: Start::InItsWindow,
        },
        thinking: NOT_ENABLED,
        signs: &["omlx"],
        ..SERVER
    },
    // docs.osaurus.ai/api. Macs.
    Provider {
        id: "osaurus",
        name: "Osaurus",
        at: At::Own {
            address: "http://127.0.0.1:1337/v1",
            start: Start::InItsWindow,
        },
        thinking: NOT_ENABLED,
        signs: &["osaurus", "apple"],
        ..SERVER
    },
    // docs.mozilla.ai/llamafile/using-llamafile/api. llama.cpp is inside, and it stayed
    // at 8080.
    Provider {
        id: "llamafile",
        name: "llamafile",
        at: At::Own {
            address: "http://localhost:8080/v1",
            start: Start::Command("llamafile --server -m <model> --mmproj <its file for pictures>"),
        },
        thinking: NONE,
        signs: &["llamacpp"],
        ..SERVER
    },
    // github.com/Niko1221/Strata, docs/DETAILS.md. Large models only.
    Provider {
        id: "strata",
        name: "Strata",
        at: At::Own {
            address: "http://127.0.0.1:8080/v1",
            start: Start::Command("strata launch --vision on"),
        },
        thinking: NONE,
        signs: &["strata"],
        ..SERVER
    },
    // github.com/mostlygeek/llama-swap. It starts the server that a model needs, and
    // hands the request on to it.
    Provider {
        id: "llama-swap",
        also: &["llamaswap"],
        name: "llama-swap",
        at: At::Own {
            address: "http://localhost:8080/v1",
            start: Start::Command("llama-swap --config <its file> --listen localhost:8080"),
        },
        thinking: NONE,
        signs: &["llama-swap"],
        ..SERVER
    },
    // github.com/exo-explore/exo, docs/api.md. One launches a model in its window first.
    // Its usual list has every model that it knows, also those that are not there.
    Provider {
        id: "exo",
        name: "exo",
        at: At::Own {
            address: "http://localhost:52415/v1",
            start: Start::InItsWindow,
        },
        thinking: NOT_ENABLED,
        list: Some("/v1/models?status=downloaded"),
        ..SERVER
    },
    // github.com/oobabooga/textgen, docs/12 - OpenAI API.md. Its app listens by itself; in
    // a terminal it takes `--api`.
    Provider {
        id: "textgen",
        also: &["text-generation-webui", "oobabooga"],
        name: "TextGen",
        at: At::Own {
            address: "http://127.0.0.1:5000/v1",
            start: Start::InItsWindow,
        },
        thinking: NOT_ENABLED,
        signs: &["user"],
        ..SERVER
    },
    // github.com/theroyallab/tabbyAPI. It asks for the key that it shows when it starts, and
    // sees only with `vision: true` in its config.yml.
    Provider {
        id: "tabbyapi",
        also: &["tabby-api"],
        name: "TabbyAPI",
        at: At::Own {
            address: "http://127.0.0.1:5000/v1",
            start: Start::Command("./start.sh --model-name <model>"),
        },
        thinking: NOT_ENABLED,
        signs: &["tabbyapi"],
        ..SERVER
    },
    // Any other that speaks Chat Completions.
    Provider {
        id: "openai-compatible",
        name: "OpenAI-compatible",
        at: At::Own {
            address: "http://localhost:8000/v1",
            start: Start::Unknown,
        },
        thinking: PERHAPS,
        ..SERVER
    },
];
