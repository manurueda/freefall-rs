//! The words behind which a sentence goes on, in the languages that Dardo hears: a row for
//! each.
//!
//! A cell holds ways to end: the last words of a sentence, in small letters and with their
//! accents. `|` stands between words that can be in one place, `^` is the beginning of the
//! sentence and `,` a mark between two words. In a script without spaces it is enough that the
//! sentence ends so.
//!
//! What a mistake costs: with a word too many, a finished sentence is held back until the next
//! pause or the end. With a word too few, half a sentence is handed over, which costs a question
//! to a model and is mended later. So whoever is in doubt holds it back.

use crate::Language;

pub struct Row {
    pub language: Language,
    /// These need another word, and so does whoever hesitates. Nothing is here that an order
    /// ends with: "on", "in", "it", "that", "me", "again", "please", "más", "lo".
    pub goes_on: &'static [&'static str],
    /// With one of these it can be over all the same.
    pub over: &'static [&'static str],
    /// One to nine in the words that `tab.rs` of `brain/instant` knows, and ten. They may go on:
    /// "ten thirty", "three hundred".
    pub numbers: &'static [&'static str],
}

/// In the order of [`Language::ALL`].
pub static ROWS: [Row; 14] = [
    Row {
        language: Language::English,
        goes_on: &[
            "a|an|the|and|or|but|nor|to|of|with|for|from|into|onto|than|as|at|by|because|if|when|while|unless|\
             although|whether|which|whose|my|your|his|our|their|its|I|we|he|she|they|every|very",
            "um|uh|uhm|er|erm|hmm",
        ],
        // "The file I asked for". Not "ask for" and "write to": with these an order begins.
        over: &[
            "asked|asking|looking|searching|waited|waiting|paid|paying|hoping for",
            "what|who it's|that's|they're for",
            "what|who it|this|that is for",
            "talked|talking|spoke|speaking|wrote|belong|belongs|listened|listening to",
            "have|has|had to",
            "if|when|whenever you|we|they want|like|need to",
            "work|works|worked|working with",
            "thinking|thought of",
            "looking|looked at",
            "where it|this|that|they came|comes|come from",
            "a while",
            "where was|am I",
        ],
        // "Open that one" is over, so it is only here where it can be a number.
        numbers: &[
            "two|three|four|five|six|seven|eight|nine|ten",
            "tab|window|terminal|page|slide|line|step|part|number|version|chapter|room|\
             at|to|for|by|until|till|from|about|around one",
        ],
    },
    Row {
        language: Language::Spanish,
        goes_on: &[
            "y|e|o|u|ni|que|de|a|en|con|para|por|sin|sobre|entre|hasta|desde|hacia|según|te|nos|os|le|les|se|pero|\
             porque|aunque|como|cuando|donde|mientras|si|el|la|los|las|un|una|unos|unas|del|al|mi|mis|tu|tus|su|sus|\
             nuestro|nuestra|cada|muy|tan",
            "eh|em|mmm",
            // "Quiero este" is over.
            ", este",
            // Where nothing comes behind "el", the speech model writes this: "lo vemos él."
            "él",
        ],
        // It stops what is done, it is the hour, and it is him.
        over: &[
            "^|, para",
            "la una",
            "a|con|contra|de|en|entre|hacia|para|por|según|sin|sobre|y|o|ni|que|como|es|era|fue|sea|solo|menos él",
        ],
        numbers: &["uno|una|dos|tres|cuatro|cinco|seis|siete|ocho|nueve|diez"],
    },
    Row {
        language: Language::French,
        goes_on: &[],
        over: &[],
        numbers: &["un|une|deux|trois|quatre|cinq|six|sept|huit|neuf|dix"],
    },
    Row {
        language: Language::German,
        goes_on: &[],
        over: &[],
        numbers: &["eins|zwei|zwo|drei|vier|fünf|sechs|sieben|acht|neun|zehn"],
    },
    Row {
        language: Language::Italian,
        goes_on: &[],
        over: &[],
        numbers: &["uno|una|due|tre|quattro|cinque|sei|sette|otto|nove|dieci"],
    },
    Row {
        language: Language::Portuguese,
        goes_on: &[],
        over: &[],
        numbers: &["um|uma|dois|duas|três|quatro|cinco|seis|sete|oito|nove|dez"],
    },
    Row {
        language: Language::Dutch,
        goes_on: &[],
        over: &[],
        numbers: &["een|één|eén|twee|drie|vier|vijf|zes|zeven|acht|negen|tien"],
    },
    Row {
        language: Language::Polish,
        goes_on: &[],
        over: &[],
        numbers: &["jeden|jedna|jedno|dwa|dwie|trzy|cztery|pięć|sześć|siedem|osiem|dziewięć|dziesięć"],
    },
    Row {
        language: Language::Greek,
        goes_on: &[],
        over: &[],
        numbers: &["ένα|μία|μια|δύο|δυο|τρία|τρεις|τέσσερα|τέσσερις|πέντε|έξι|επτά|εφτά|οκτώ|οχτώ|εννέα|εννιά|δέκα"],
    },
    Row {
        language: Language::Arabic,
        goes_on: &[],
        over: &[],
        numbers: &[
            "واحد|واحدة|اثنان|اثنين|إثنان|إثنين|ثلاثة|ثلاث|أربعة|أربع|اربعة|خمسة|خمس|ستة|ست|سبعة|سبع|\
             ثمانية|ثماني|ثمان|تسعة|تسع|عشرة|عشر",
        ],
    },
    Row {
        language: Language::Japanese,
        goes_on: &[],
        over: &[],
        numbers: &["一|いち|二|三|さん|四|よん|五|六|ろく|七|なな|八|はち|九|きゅう|十|じゅう"],
    },
    Row {
        language: Language::Korean,
        goes_on: &[],
        over: &[],
        numbers: &["하나|둘|셋|넷|다섯|여섯|일곱|여덟|아홉|열"],
    },
    Row {
        language: Language::Chinese,
        goes_on: &[],
        over: &[],
        numbers: &["一|二|两|兩|三|四|五|六|七|八|九|十"],
    },
    Row {
        language: Language::Vietnamese,
        goes_on: &[],
        over: &[],
        numbers: &["một|hai|ba|bốn|năm|sáu|bảy|bẩy|tám|chín|mười"],
    },
];
