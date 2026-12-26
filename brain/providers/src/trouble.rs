//! Why somebody cannot think for Dardo now, and what the user can do about it. Each has
//! all that its sentence needs, so it is said in the language that they read.

use std::fmt;

use dardo_language::{ENGLISH, Texts, unready};

use crate::provider::{At, Program, Provider, Start};
use crate::table::find;

/// `of` is whose models they are, as people know them: "OpenAI".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The program of the plan is not on this computer.
    NoProgram(Program),
    /// Nobody is signed in to it.
    NoSignIn(Program),
    /// They gave none. `name`: what it is given under.
    NoKey { of: String, name: String, choose_in: Where },
    /// It is saved, and this is why the system does not hand it out.
    KeyIsKept { of: String, why: NotOpen },
    /// What they typed cannot be one.
    IsNoKey,
    /// They do not take it. `page`: where one makes one.
    BadKey {
        of: &'static str,
        page: Option<&'static str>,
    },
    /// Nothing is left to pay with.
    NoMoney { of: &'static str },
    /// All that one gets there for now is used up. `wait`: the seconds until there is more,
    /// if they said it.
    NoMore { of: &'static str, wait: Option<u64> },
    /// They have no such model, or not for this user.
    NoModel {
        of: &'static str,
        id: &'static str,
        model: String,
        choose_in: Where,
    },
    /// It takes no pictures.
    Blind {
        id: &'static str,
        model: String,
        choose_in: Where,
    },
    /// It has too little room for what it was told.
    NoRoom {
        id: &'static str,
        model: String,
        choose_in: Where,
    },
    /// None that is there does. `get`: what brings one, in a terminal.
    AllBlind { of: &'static str, get: Option<String> },
    /// Only the user knows which one they want. `models`: those that there are, if anybody
    /// says it.
    WhichModel { of: &'static str, models: Vec<String> },
    /// `such_as`: how one looks.
    NoAddress {
        of: &'static str,
        id: &'static str,
        such_as: &'static str,
        why: NoAddress,
        choose_in: Where,
    },
    /// Somebody answers there who offers no models.
    BadAddress { of: &'static str, address: String },
    /// Nobody answers there, and it is a server of the user's.
    Away {
        of: &'static str,
        address: String,
        start: Start,
    },
    /// Nobody answers there, and that is mostly the connection of the user.
    Unreached { of: &'static str },
    /// They have too much to do, or a problem of their own.
    Busy { of: &'static str },
    /// Not a word came in so many minutes.
    Slow { of: &'static str, minutes: u64 },
    /// The answer had begun, and does not go on.
    BrokeOff { of: &'static str },
    /// The answer was complete, and nothing stood in it.
    NoWords { of: &'static str },
    /// They answered, and with nothing that anybody could use: this.
    Odd { of: &'static str, said: String },
    /// They can think, and this is why that could not be written down.
    NotKept { of: &'static str, why: NotOpen },
    /// It is nobody: it plays what a file says.
    Scripted,
}

/// Where the user gives Dardo a key or an address, and takes another model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Where {
    /// They type it.
    #[default]
    Terminal,
    /// In the settings of the app.
    Settings,
    /// Where they read it.
    Here,
}

/// Why there is no address that Dardo could use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoAddress {
    /// Only the user knows it.
    Unknown,
    /// What they gave is none.
    IsNone,
    /// It has a name or a password in it.
    HasPassword,
    /// Whoever is on the way there could read what goes to it.
    IsOpen,
}

/// Why a key, or whom the user chose, cannot be saved or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotOpen {
    /// No program keeps passwords here. Only a Linux can be without one.
    NoKeyring,
    /// The keyring asked the user something, and they closed it or said nothing.
    NoAnswer,
    /// This, in the words of the system, or of whoever could not write a file.
    Says(String),
}

impl Trouble {
    /// In a sentence or two: what is the matter, and what they can do.
    pub fn told(&self, texts: &Texts) -> String {
        match (self.matter(texts), self.step(texts)) {
            (matter, Some(step)) => texts.writing.sentences(&matter, &step),
            (matter, None) => matter,
        }
    }

    fn matter(&self, texts: &Texts) -> String {
        let says = &texts.unready;
        let quoted = |words: &str| texts.writing.quoted(words);
        match self {
            Trouble::NoProgram(Program { name, page, .. }) => says.no_program(name, page),
            Trouble::NoSignIn(Program { name, sign_in, .. }) => says.no_sign_in(&quoted(sign_in), name),
            Trouble::NoKey { of, .. } => says.no_key(of),
            Trouble::KeyIsKept { of, why } => says.key_is_kept(of, &why.told(texts)),
            Trouble::IsNoKey => says.is_no_key.into(),
            Trouble::BadKey { of, .. } => says.bad_key(of),
            Trouble::NoMoney { of } => says.no_money(of),
            Trouble::NoMore { of, .. } => says.no_more(of),
            Trouble::NoModel { of, model, .. } => says.no_model(&quoted(model), of),
            Trouble::Blind { model, .. } => says.blind(&quoted(model)),
            Trouble::NoRoom { model, .. } => says.no_room(&quoted(model)),
            Trouble::AllBlind { of, .. } => says.all_blind(of),
            Trouble::WhichModel { of, models } if models.is_empty() => says.write_model(of),
            Trouble::WhichModel { of, .. } => says.which_model(of),
            Trouble::NoAddress { of, such_as, why, .. } => match why {
                NoAddress::Unknown => says.no_address(such_as, of),
                NoAddress::IsNone => says.is_no_address(such_as),
                NoAddress::HasPassword => says.has_password.into(),
                NoAddress::IsOpen => says.is_open.into(),
            },
            Trouble::BadAddress { of, address } => says.bad_address(address, of),
            Trouble::Away { of, address, .. } => says.away(address, of),
            Trouble::Unreached { of } => says.unreached(of),
            Trouble::Busy { of } => says.busy(of),
            Trouble::Slow { of, minutes } => says.slow(*minutes, of),
            Trouble::BrokeOff { of } => says.broke_off(of),
            Trouble::NoWords { of } => says.no_words(of),
            Trouble::Odd { of, said } => says.odd(of, said),
            Trouble::NotKept { of, why } => says.not_kept(of, &why.told(texts)),
            Trouble::Scripted => texts.refused.only_a_script.into(),
        }
    }

    /// `None`: the other sentence says it, or they look at it.
    fn step(&self, texts: &Texts) -> Option<String> {
        let (says, page) = (&texts.unready, texts.window.models);
        let quoted = |words: &str| texts.writing.quoted(words);
        let type_it = |command: String| says.type_it(&quoted(&command));
        let another = |id: &str, choose_in: &Where| match choose_in {
            Where::Terminal => Some(says.see_models(&quoted(&format!("dardo models {id}")))),
            Where::Settings => Some(says.take_another(page)),
            Where::Here => None,
        };
        match self {
            Trouble::NoKey { name, choose_in, .. } => match choose_in {
                Where::Here => None,
                // They have a place for whoever thinks, and none for who only listens or judges.
                Where::Settings if find(name).is_some() => Some(says.give_key(page)),
                Where::Settings | Where::Terminal => Some(type_it(format!("dardo key {name}"))),
            },
            Trouble::BadKey { page, .. } => page.map(|page| says.see_key(page)),
            Trouble::NoMore { wait, .. } => Some(match wait {
                Some(seconds) => again_in(*seconds, says),
                None => says.later.into(),
            }),
            Trouble::NoRoom { id, .. } if find(id).is_some_and(Provider::is_their_own) => Some(says.more_room.into()),
            Trouble::NoModel { id, choose_in, .. }
            | Trouble::Blind { id, choose_in, .. }
            | Trouble::NoRoom { id, choose_in, .. } => another(id, choose_in),
            Trouble::AllBlind { get, .. } => get.as_ref().map(|command| says.get_one(&quoted(command))),
            Trouble::NoAddress { id, choose_in, .. } => match choose_in {
                Where::Terminal => Some(type_it(format!("dardo use {id}:MODEL --at ADDRESS"))),
                Where::Settings => Some(says.give_address(page)),
                Where::Here => None,
            },
            Trouble::BadAddress { address, .. } => Some(match address.contains("/v1") {
                true => says.is_it_right.into(),
                false => says.is_v1_missing.into(),
            }),
            Trouble::Away { of, start, .. } => match start {
                Start::Command(command) => Some(says.start_it(&quoted(command))),
                Start::InItsWindow => Some(says.start_there(of)),
                Start::Unknown => None,
            },
            _ => None,
        }
    }
}

/// For a terminal, a log or a model.
impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.told(ENGLISH))
    }
}

/// Never too early, and in the unit that people would say.
fn again_in(seconds: u64, says: &unready::Texts) -> String {
    match seconds {
        0..90 => says.in_seconds(seconds.max(1)),
        90..5400 => says.in_minutes(seconds.div_ceil(60)),
        _ => says.in_hours(seconds.div_ceil(3600)),
    }
}

/// Those that anybody can have with one of the table.
impl Provider {
    pub fn no_key(&self, choose_in: Where) -> Trouble {
        Trouble::NoKey {
            of: self.name.into(),
            name: self.key_name().unwrap_or(self.id).into(),
            choose_in,
        }
    }

    /// They do not take what they were shown: the key, or that somebody signed in to the
    /// program of a plan.
    pub fn bad_key(&self) -> Trouble {
        match self.at {
            At::Program(program) => Trouble::NoSignIn(program),
            _ => Trouble::BadKey {
                of: self.name,
                page: self.key.and_then(|key| key.page),
            },
        }
    }

    pub fn no_address(&self, why: NoAddress, choose_in: Where) -> Trouble {
        let place = find(self.place()).map_or(self.at, |other| other.at);
        let such_as = match place {
            At::Web(like) | At::Theirs(like) | At::Own { address: like, .. } => like,
            At::With(_) | At::Program(_) => "",
        };
        Trouble::NoAddress {
            of: self.name,
            id: self.id,
            such_as,
            why,
            choose_in,
        }
    }

    /// Nobody answers at this address.
    pub fn away(&self, address: &str) -> Trouble {
        match self.at {
            At::Own { start, .. } => Trouble::Away {
                of: self.name,
                address: address.into(),
                start,
            },
            _ => Trouble::Unreached { of: self.name },
        }
    }
}

/// For a terminal, in a word or two.
impl fmt::Display for NoAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NoAddress::Unknown => "no address",
            NoAddress::IsNone => "its address is none",
            NoAddress::HasPassword => "a password is in its address",
            NoAddress::IsOpen => "its address is not safe",
        })
    }
}

impl NotOpen {
    /// In a sentence, to stand behind what does not go because of it.
    pub fn told(&self, texts: &Texts) -> String {
        match self {
            NotOpen::NoKeyring => texts.unready.no_keyring.into(),
            NotOpen::NoAnswer => texts.unready.keyring_waits.into(),
            NotOpen::Says(words) => words.clone(),
        }
    }
}

/// For a terminal, a log or a model.
impl fmt::Display for NotOpen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.told(ENGLISH))
    }
}

#[cfg(test)]
mod tests {
    use dardo_language::Written;

    use super::*;

    fn of(id: &str) -> &'static Provider {
        find(id).unwrap()
    }

    #[test]
    fn what_is_missing_is_said_with_where_it_goes() {
        let [openai, vllm] = ["openai", "vllm"].map(of);
        let judge = |choose_in| Trouble::NoKey {
            of: "TypeSafe".into(),
            name: "typesafe".into(),
            choose_in,
        };
        let model = |choose_in| Trouble::NoModel {
            of: "OpenAI",
            id: "openai",
            model: "gpt-x".into(),
            choose_in,
        };
        let blind = |choose_in| Trouble::Blind {
            id: "groq",
            model: "reads".into(),
            choose_in,
        };
        let no_address = |choose_in| of("azure").no_address(NoAddress::Unknown, choose_in);
        for (trouble, says) in [
            (openai.no_key(Where::Here), "OpenAI needs a key."),
            (
                openai.no_key(Where::Settings),
                "OpenAI needs a key. Give it one in the settings, under Models.",
            ),
            (
                openai.no_key(Where::Terminal),
                "OpenAI needs a key. Type “dardo key openai” in a terminal, then start Dardo again.",
            ),
            (
                vllm.no_key(Where::Terminal),
                "vLLM needs a key. Type “dardo key vllm” in a terminal, then start Dardo again.",
            ),
            (
                judge(Where::Settings),
                "TypeSafe needs a key. Type “dardo key typesafe” in a terminal, then start Dardo again.",
            ),
            (
                model(Where::Terminal),
                "OpenAI has no model “gpt-x”, or not for you. To see those that there are, type “dardo models \
                 openai” in a terminal.",
            ),
            (
                model(Where::Settings),
                "OpenAI has no model “gpt-x”, or not for you. Take another one in the settings, under Models.",
            ),
            (
                blind(Where::Here),
                "“reads” takes no pictures, and Dardo has to show it the screen.",
            ),
            (
                no_address(Where::Here),
                "Microsoft Foundry needs an address, which looks like https://<resource>.openai.azure.com/openai/v1.",
            ),
            (
                no_address(Where::Terminal),
                "Microsoft Foundry needs an address, which looks like https://<resource>.openai.azure.com/openai/v1. \
                 Type “dardo use azure:MODEL --at ADDRESS” in a terminal, then start Dardo again.",
            ),
        ] {
            assert_eq!(trouble.to_string(), says);
        }
    }

    #[test]
    fn who_does_not_answer_well_is_named_with_what_helps() {
        let plan = |id| match of(id).at {
            At::Program(program) => program,
            other => panic!("{other:?}"),
        };
        let no_room = |id| Trouble::NoRoom {
            id,
            model: "m".into(),
            choose_in: Where::Settings,
        };
        for (trouble, says) in [
            (
                Trouble::NoProgram(plan("claude-code")),
                "Dardo does not find Claude Code on this computer. Get it here: https://claude.com/claude-code",
            ),
            (
                Trouble::NoSignIn(plan("chatgpt")),
                "Nobody is signed in to Codex CLI. Type “codex login” in a terminal and sign in.",
            ),
            (
                of("openai").bad_key(),
                "OpenAI does not accept this key. Look at it here: https://platform.openai.com/api-keys",
            ),
            (of("vllm").bad_key(), "vLLM does not accept this key."),
            (
                Trouble::NoMoney { of: "DeepSeek" },
                "Nothing is left to pay DeepSeek with. Top up your account there, or take another model.",
            ),
            (
                of("ollama").away("http://localhost:11434/v1"),
                "Ollama does not answer at http://localhost:11434/v1. Is it running? To start it, type “ollama serve” \
                 in a terminal.",
            ),
            (
                of("lmstudio").away("http://localhost:1234/v1"),
                "LM Studio does not answer at http://localhost:1234/v1. Is it running? Start its server in LM Studio.",
            ),
            (
                of("openai").away("https://api.openai.com/v1"),
                "Dardo cannot reach OpenAI. Check your connection or proxy, then try again.",
            ),
            (
                Trouble::BadAddress {
                    of: "LiteLLM",
                    address: "http://localhost:4000".into(),
                },
                "LiteLLM answers at http://localhost:4000, but not as a model does. Is /v1 missing at the end?",
            ),
            (
                Trouble::Slow { of: "Jan", minutes: 3 },
                "Jan has not said a word in 3 minutes.",
            ),
            (
                Trouble::BrokeOff { of: "Mistral" },
                "Mistral broke off in the middle of its answer. Try again.",
            ),
            (
                Trouble::NoWords { of: "vLLM" },
                "vLLM answered without a word. Take another model.",
            ),
            (
                no_room("lmstudio"),
                "“m” has too little room for all that Dardo tells it. Load it there with a context length of 20,000 \
                 or more.",
            ),
            (
                no_room("groq"),
                "“m” has too little room for all that Dardo tells it. Take another one in the settings, under Models.",
            ),
        ] {
            assert_eq!(trouble.to_string(), says);
        }
    }

    #[test]
    fn a_wait_is_said_as_people_say_it() {
        let of = "Groq";
        for (wait, says) in [
            (Some(0), "Try again in 1 second."),
            (Some(62), "Try again in 62 seconds."),
            (Some(120), "Try again in 2 minutes."),
            (Some(121), "Try again in 3 minutes."),
            (Some(3600), "Try again in 60 minutes."),
            (Some(18000), "Try again in 5 hours."),
            (None, "Try again later, or take another model."),
        ] {
            let told = Trouble::NoMore { of, wait }.to_string();
            assert_eq!(told, format!("Groq gives you no more for now. {says}"));
        }
    }

    /// Whoever shows it has no words of its own for it.
    #[test]
    fn it_is_said_in_the_language_that_they_read() {
        let spanish = Written::of("es").unwrap().texts();
        assert_eq!(
            of("xai").no_key(Where::Settings).told(spanish),
            "Grok necesita una clave. Dásela en los ajustes, en Modelos."
        );
    }

    /// Only what the system says itself is as it says it.
    #[test]
    fn what_does_not_open_is_said_inside_of_the_sentence_and_in_its_language() {
        let spanish = Written::of("es").unwrap().texts();
        let kept = |why| Trouble::KeyIsKept { of: "Groq".into(), why };
        for (trouble, english, in_spanish) in [
            (
                kept(NotOpen::NoAnswer),
                "The key of Groq is saved, but your system does not hand it out: Your keyring asked you something and \
                 got no answer.",
                "La clave de Groq está guardada, pero tu sistema no la entrega: Tu llavero te ha preguntado algo y no \
                 ha recibido respuesta.",
            ),
            (
                kept(NotOpen::Says("Llavero bloqueado.".into())),
                "The key of Groq is saved, but your system does not hand it out: Llavero bloqueado.",
                "La clave de Groq está guardada, pero tu sistema no la entrega: Llavero bloqueado.",
            ),
            (
                Trouble::NotKept {
                    of: "Groq",
                    why: NotOpen::NoKeyring,
                },
                "Groq answers, but Dardo could not write that down: There is no keyring here. GNOME Keyring, KWallet \
                 and KeePassXC are one.",
                "Groq contesta, pero Dardo no ha podido apuntarlo: Aquí no hay ningún llavero. Sirven GNOME Keyring, \
                 KWallet y KeePassXC.",
            ),
        ] {
            assert_eq!([trouble.to_string(), trouble.told(spanish)], [english, in_spanish]);
        }
    }
}
