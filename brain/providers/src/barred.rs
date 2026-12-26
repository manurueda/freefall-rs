//! Plans that people pay for and that Dardo may not use, or not as far as anybody
//! knows. Whoever has one is told why, what to use instead, and where that stands.

use dardo_language::Texts;

use crate::table::find;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Barred {
    /// What people may write before a model for it.
    pub ids: &'static [&'static str],
    /// As people know them: one, or several of the same company that go together.
    pub plans: &'static [&'static str],
    pub company: &'static str,
    pub why: WhyNot,
    /// The provider of the table to take with a key: one with models of the same maker,
    /// or with those of many.
    pub instead: &'static str,
    /// Of the company's, for a user to open: it says why.
    pub page: &'static str,
}

/// What their own terms and pages say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyNot {
    /// No other program may use it.
    NoOthers,
    /// Only programming tools may.
    OnlyTools,
    /// Only programs that they name may.
    OnlyNamed,
    /// Nothing of a way for others.
    NoWay,
    /// Nothing that settles it, as far as anybody has read.
    Unclear,
}

impl Barred {
    /// It ends with the address of the page, and nothing is behind that: one can press or
    /// copy it.
    pub fn told(&self, texts: &Texts) -> String {
        let (says, company) = (&texts.barred, self.company);
        let plans: Vec<String> = self.plans.iter().map(|plan| plan.to_string()).collect();
        let plan = texts.writing.and(&plans);
        let why = match self.why {
            WhyNot::NoOthers => says.no_others(company, &plan),
            WhyNot::OnlyTools => says.only_tools(company, &plan),
            WhyNot::OnlyNamed => says.only_named(company, &plan),
            WhyNot::NoWay => says.no_way(&plan),
            WhyNot::Unclear => says.unclear(&plan),
        };
        let instead = find(self.instead).map_or(self.instead, |provider| provider.name);
        let said = texts.writing.sentences(&why, &says.with_a_key(instead));
        texts.writing.sentences(&said, &says.see(company, self.page))
    }
}

/// As their terms and pages were on 26 December 2026.
pub const BARRED: &[Barred] = &[
    // Seven programs may use Ultra, as a trial until 9 January 2027. Pro is for no
    // other program.
    Barred {
        ids: &["antigravity", "gemini-cli"],
        plans: &["Google AI Pro", "Google AI Ultra"],
        company: "Google",
        why: WhyNot::OnlyNamed,
        instead: "gemini",
        page: "https://aistudio.google.com/docs/google-ai-plan-in-other-apps",
    },
    // One's own programs are ruled out in words.
    Barred {
        ids: &["zai-coding-plan", "glm-coding-plan"],
        plans: &["GLM Coding Plan"],
        company: "Z.ai",
        why: WhyNot::OnlyTools,
        instead: "zai",
        page: "https://docs.z.ai/legal-agreement/subscription-terms",
    },
    // Any other program gets an error.
    Barred {
        ids: &["alibaba-coding-plan", "qwen-code"],
        plans: &["Alibaba Coding Plan"],
        company: "Alibaba",
        why: WhyNot::OnlyTools,
        instead: "alibaba",
        page: "https://www.alibabacloud.com/help/en/model-studio/coding-plan",
    },
    // Tools for programming and agents, while a person is using them.
    Barred {
        ids: &["alibaba-token-plan"],
        plans: &["Alibaba Token Plan"],
        company: "Alibaba",
        why: WhyNot::Unclear,
        instead: "alibaba",
        page: "https://www.alibabacloud.com/help/en/model-studio/token-plan-permissions-and-usage",
    },
    // Cursor became Grok Build on 30 November 2026 and has the same plans. Its terms
    // answer 403 to a program, so nobody has read them.
    Barred {
        ids: &["grok-build", "supergrok", "cursor"],
        plans: &["SuperGrok", "X Premium", "Cursor"],
        company: "xAI",
        why: WhyNot::OnlyNamed,
        instead: "xai",
        page: "https://docs.grok.com/x-subscription/usage-limits",
    },
    // Editors for programming, and not what automates.
    Barred {
        ids: &["kiro"],
        plans: &["Kiro"],
        company: "Amazon",
        why: WhyNot::OnlyTools,
        instead: "bedrock",
        page: "https://kiro.dev/faq",
    },
    // Agents may, while a person is using them, and the plan is meant for programming.
    Barred {
        ids: &["kimi-code"],
        plans: &["Kimi Code"],
        company: "Moonshot AI",
        why: WhyNot::Unclear,
        instead: "moonshot",
        page: "https://www.kimi.com/code/docs/en/",
    },
    Barred {
        ids: &["opencode-go"],
        plans: &["OpenCode Go"],
        company: "OpenCode",
        why: WhyNot::OnlyTools,
        instead: "opencode",
        page: "https://opencode.ai/docs/go",
    },
    Barred {
        ids: &["augment"],
        plans: &["Augment"],
        company: "Augment",
        why: WhyNot::OnlyTools,
        instead: "openrouter",
        page: "https://www.augmentcode.com/legal/professional-terms-of-service",
    },
    Barred {
        ids: &["zed"],
        plans: &["Zed Pro"],
        company: "Zed",
        why: WhyNot::NoOthers,
        instead: "openrouter",
        page: "https://zed.dev/terms",
    },
    Barred {
        ids: &["jetbrains-ai"],
        plans: &["JetBrains AI"],
        company: "JetBrains",
        why: WhyNot::NoOthers,
        instead: "openrouter",
        page: "https://www.jetbrains.com/legal/docs/terms/jetbrains-ai-platform/",
    },
    // Others may start its program, and no page says that the plan pays for it.
    Barred {
        ids: &["factory", "droid"],
        plans: &["Factory Pro", "Factory Plus", "Factory Max"],
        company: "Factory",
        why: WhyNot::Unclear,
        instead: "openrouter",
        page: "https://factory.com/pricing",
    },
    Barred {
        ids: &["kagi"],
        plans: &["Kagi Ultimate"],
        company: "Kagi",
        why: WhyNot::NoWay,
        instead: "openrouter",
        page: "https://help.kagi.com/kagi/plans/ultimate-plan.html",
    },
    Barred {
        ids: &["brave-leo", "leo"],
        plans: &["Brave Leo Premium"],
        company: "Brave",
        why: WhyNot::NoWay,
        instead: "openrouter",
        page: "https://brave.com/leo/",
    },
    Barred {
        ids: &["raycast"],
        plans: &["Raycast Pro"],
        company: "Raycast",
        why: WhyNot::NoWay,
        instead: "openrouter",
        page: "https://manual.raycast.com/ai",
    },
    Barred {
        ids: &["warp"],
        plans: &["Warp"],
        company: "Warp",
        why: WhyNot::NoWay,
        instead: "openrouter",
        page: "https://docs.warp.dev/agents/inference/custom-inference-endpoint/",
    },
    // It was Windsurf.
    Barred {
        ids: &["devin", "windsurf"],
        plans: &["Devin"],
        company: "Cognition",
        why: WhyNot::NoWay,
        instead: "openrouter",
        page: "https://docs.devin.ai/admin/billing/self-serve.md",
    },
    // Only its own agent, and not its models.
    Barred {
        ids: &["amp"],
        plans: &["Amp"],
        company: "Amp",
        why: WhyNot::NoWay,
        instead: "openrouter",
        page: "https://ampcode.com/docs/pricing",
    },
    // The key of its API has an account of its own, which no plan fills.
    Barred {
        ids: &["perplexity-pro", "perplexity-max"],
        plans: &["Perplexity Pro", "Perplexity Max"],
        company: "Perplexity",
        why: WhyNot::NoWay,
        instead: "perplexity",
        page: "https://docs.perplexity.ai/docs/getting-started/projects",
    },
    Barred {
        ids: &["byteplus-coding-plan", "byteplus-agent-plan"],
        plans: &["Coding Plan", "Agent Plan"],
        company: "BytePlus",
        why: WhyNot::OnlyTools,
        instead: "byteplus",
        page: "https://docs.byteplus.com/docs/en/modelark/coding-plan-personal-plan-overview.md",
    },
    Barred {
        ids: &["tencent-token-plan"],
        plans: &["Token Plan"],
        company: "Tencent",
        why: WhyNot::OnlyTools,
        instead: "tencent",
        page: "https://www.tencentcloud.com/document/product/1300/81315",
    },
    Barred {
        ids: &["mimo-token-plan"],
        plans: &["MiMo Token Plan"],
        company: "Xiaomi",
        why: WhyNot::OnlyTools,
        instead: "openrouter",
        page: "https://mimo.mi.com/docs/en-US/tokenplan/Token%20Plan/subscription",
    },
    Barred {
        ids: &["inference-pass"],
        plans: &["Inference Pass"],
        company: "Inference.net",
        why: WhyNot::OnlyTools,
        instead: "inference-net",
        page: "https://inference.net/plans/",
    },
    Barred {
        ids: &["featherless-chat"],
        plans: &["Featherless Chat"],
        company: "Featherless",
        why: WhyNot::OnlyNamed,
        instead: "featherless",
        page: "https://featherless.ai/pricing",
    },
    Barred {
        ids: &["devpass"],
        plans: &["DevPass"],
        company: "LLM Gateway",
        why: WhyNot::OnlyNamed,
        instead: "llmgateway",
        page: "https://devpass.llmgateway.io/legal/terms",
    },
];

#[cfg(test)]
mod tests {
    use dardo_language::{ENGLISH, Written};

    use super::*;

    #[test]
    fn whoever_has_such_a_plan_reads_why_what_works_and_where_that_stands() {
        let spanish = Written::of("es").unwrap().texts();
        for (id, texts, says) in [
            (
                "gemini-cli",
                ENGLISH,
                "Google allows Google AI Pro and Google AI Ultra only in programs that it names, and Dardo is none of \
                 them. Dardo does work with a key of Gemini. What Google says: \
                 https://aistudio.google.com/docs/google-ai-plan-in-other-apps",
            ),
            (
                "gemini-cli",
                spanish,
                "Google solo permite Google AI Pro y Google AI Ultra en los programas que nombra, y Dardo no es uno \
                 de ellos. Dardo sí funciona con una clave de Gemini. Lo que dice Google: \
                 https://aistudio.google.com/docs/google-ai-plan-in-other-apps",
            ),
            (
                "glm-coding-plan",
                ENGLISH,
                "Z.ai allows GLM Coding Plan only in programming tools, and Dardo is none. Dardo does work with a key \
                 of GLM. What Z.ai says: https://docs.z.ai/legal-agreement/subscription-terms",
            ),
            (
                "kimi-code",
                ENGLISH,
                "It is not clear yet whether other programs may use Kimi Code. Dardo does work with a key of Kimi. \
                 What Moonshot AI says: https://www.kimi.com/code/docs/en/",
            ),
            (
                "zed",
                ENGLISH,
                "Zed does not let other programs use Zed Pro. Dardo does work with a key of OpenRouter. What Zed says: \
                 https://zed.dev/terms",
            ),
            (
                "windsurf",
                ENGLISH,
                "There is no documented way for other programs to use Devin. Dardo does work with a key of \
                 OpenRouter. What Cognition says: https://docs.devin.ai/admin/billing/self-serve.md",
            ),
        ] {
            let plan = BARRED.iter().find(|plan| plan.ids.contains(&id)).unwrap();
            assert_eq!(plan.told(texts), says);
        }
    }

    #[test]
    fn each_has_a_page_that_one_can_open() {
        for Barred { plans, page, .. } in BARRED {
            assert!(page.starts_with("https://") && !page.contains(' '), "{plans:?}");
        }
    }
}
