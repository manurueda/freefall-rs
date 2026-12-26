//! What the table says of one who offers models.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    /// As it is written before the model, and in the settings: `openai`.
    pub id: &'static str,
    /// What else is written for it before the model.
    pub also: &'static [&'static str],
    /// As people know it.
    pub name: &'static str,
    /// Who gets what the model is sent, as people know them.
    pub company: &'static str,
    /// They hand it on to somebody else, whom the name of the model tells:
    /// `google/gemini-3.1-flash-lite`.
    pub passes_on: bool,
    pub at: At,
    pub key: Option<Key>,
    pub speaks: Speaks,
    /// How to ask for little thinking. None: nothing is said of it, or only its
    /// adapter knows.
    pub thinking: &'static [Thinking],
    pub keeps: Keeps,
    /// The model to start with: it sees, and it answers soon. `None`: only the
    /// user knows one.
    pub start: Option<&'static str>,
    /// What the user pays there by the month pays for it, too: the key belongs to a plan.
    pub by_plan: bool,
    /// The path of a list that says of each model what it can, from the root of the
    /// server. `None`: the usual one, behind the address, says all that they tell.
    pub list: Option<&'static str>,
    /// What their models have in `owned_by`. Several servers listen at the same place by
    /// themselves, and this tells which one it is. Empty: they never sign.
    pub signs: &'static [&'static str],
}

/// Where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// At an address of the company's.
    Web(&'static str),
    /// The same, but a part of it is only the user's: `<` and `>` stand around
    /// the name of that part.
    Theirs(&'static str),
    /// Where the provider of that name is, with the same key.
    With(&'static str),
    /// A server that the user runs, and where it listens by itself.
    Own { address: &'static str, start: Start },
    /// A program of the company's on this computer, signed in to the user's plan.
    Program(Program),
}

/// What starts a server of the user's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// This, in a terminal.
    Command(&'static str),
    /// A switch in its own window.
    InItsWindow,
    /// Only the user knows it.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Program {
    /// As people know it.
    pub name: &'static str,
    /// Where one gets it.
    pub page: &'static str,
    /// What signs the user in to their plan, in a terminal.
    pub sign_in: &'static str,
}

/// A key, as the settings and people name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// As `[keys]` in the settings names it.
    pub id: &'static str,
    /// Whose it is, as people write it. That is not always the company: Google
    /// calls its own a Gemini key.
    pub of: &'static str,
    /// The variables that may hold it. The first one that is set counts.
    pub variables: &'static [&'static str],
    /// The header that it goes in, alone. `None`: `authorization: Bearer`.
    pub header: Option<&'static str>,
    /// Where one makes it. `None`: whoever runs the server did.
    pub page: Option<&'static str>,
}

/// The protocol, with what is different about it there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaks {
    /// Chat Completions, which most speak.
    Chat(Chat),
    /// OpenAI's Responses.
    Responses,
    /// Anthropic's Messages.
    Messages,
    /// Gemini's own.
    Gemini,
    /// The same, with a model that was made to use a computer.
    GeminiComputer,
    /// Ollama's own.
    Ollama,
    /// Claude Code, kept running.
    ClaudeCode,
    /// Codex, through its app server.
    Codex,
}

/// What somebody takes of Chat Completions: no two take quite the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chat {
    /// It takes a temperature of ours.
    pub temperature: bool,
    /// It takes the question how much a reply used.
    pub usage: bool,
    /// Its name for the longest that a reply may be.
    pub longest: &'static str,
    pub picture: Picture,
    /// Every model of it points on the grid of 0 to 1000.
    pub on_grid: bool,
    /// Goes with every request.
    pub header: Option<(&'static str, &'static str)>,
}

/// How a picture is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    /// `{"url": "data:…"}`, as OpenAI has it.
    Object,
    /// The address alone.
    Text,
    /// As an object that asks for all of it: otherwise it is made small first.
    Whole,
}

/// One way to ask a model for little thinking before it writes. Whoever has more
/// than one is asked with the first that the model does not refuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thinking {
    /// Goes on top of the request, as one JSON object.
    pub fields: &'static str,
    /// It thinks all the same, so its reply needs room for that.
    pub thinks: bool,
}

/// Whether they keep what a model read, so that the next request, which begins with
/// the same, costs less and is answered sooner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keeps {
    /// By themselves, or they do not say.
    Unasked,
    /// When a request asks for it.
    Asked(Ask),
    /// All of it costs the same again each time.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ask {
    /// Goes on top of the request, as one JSON object.
    pub fields: &'static str,
    /// Only models with this in their name need it. Empty: all of them.
    pub of: &'static str,
}

impl Provider {
    /// A plan of the user's, through the program that they signed in to.
    pub fn is_a_plan(&self) -> bool {
        matches!(self.at, At::Program(_))
    }

    /// A server that the user runs, on this computer or on another.
    pub fn is_their_own(&self) -> bool {
        matches!(self.at, At::Own { .. })
    }

    /// Its models write, and so one can talk with them. One for computers answers with
    /// clicks.
    pub fn can_talk(&self) -> bool {
        !matches!(self.speaks, Speaks::GeminiComputer)
    }

    /// Who thinks, for a sentence about them: Claude Code is only the program.
    pub fn thinker(&self) -> &'static str {
        match self.speaks {
            Speaks::ClaudeCode => "Claude",
            _ => self.name,
        }
    }

    /// Without its key it answers nothing. A server of the user's may do without.
    pub fn needs_key(&self) -> bool {
        self.key.is_some() && !self.is_their_own()
    }

    /// The name that a key for it is saved under. Each server of the user's may have
    /// one of its own.
    pub fn key_name(&self) -> Option<&'static str> {
        let key = self.key?;
        Some(if self.is_their_own() { self.id } else { key.id })
    }

    /// The name that its address goes by in the settings.
    pub fn place(&self) -> &'static str {
        match self.at {
            At::With(other) => other,
            _ => self.id,
        }
    }

    /// Where it is before the settings say anything else. `None`: there is no
    /// address, or a part of it is missing.
    pub fn address(&self) -> Option<&'static str> {
        match self.at {
            At::Web(address) | At::Own { address, .. } => Some(address),
            At::Theirs(_) | At::With(_) | At::Program(_) => None,
        }
    }
}
