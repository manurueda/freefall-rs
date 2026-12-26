//! Between two sentences stands a `|`.

use super::*;

/// They may speak English or Spanish.
const BOTH: Tongue = Tongue::UNKNOWN;

const OVER_IN_ENGLISH: &str = "Turn it on.|Turn it off.|Log in.|Log out.|Zoom in.|Zoom out.|Scroll down.|Scroll up.|\
    Open that one.|Close this one.|Open the second one.|Take the other one.|Go back.|Start over.|Move it away.|\
    Put it here.|Take me there.|Open this.|Read that.|Print these.|Delete those.|Read it.|Send it to me.|\
    Write to him.|Reply to her.|Call them.|Do it for us.|I will call you.|Try it again.|Do it now.|Stop it then.|\
    Save this too.|Open it, please.|Open the mail.|Close all the tabs.|Find the bill from last month.|\
    Play the next song.|Make it bigger.|Turn the volume down.|Add it to my notes.|Set a timer for ten minutes.|\
    Look up the next train.|Mute the sound.|Is the train late?|What is it for?";

const OVER_IN_SPANISH: &str = "Ponlo más alto.|Quiero este.|Es para ti.|Abre el correo.|Cierra esta pestaña.|\
    Baja un poco.|Un poco más.|Sube el volumen.|Quita el sonido.|Vuelve atrás.|Quiero ese.|Dame otro.|\
    Léeme la última nota.|Busca la factura de mayo.|Mándalo ya.|Envíaselo a él.|Dímelo a mí.|Hazlo tú.|\
    Hazlo otra vez.|Apaga la luz.|Creo que sí.|Mejor que no.|Abre la de ayer.|Cierra todo.|Ponlo aquí.|\
    Déjalo así.|Guarda los cambios.|Borra la última línea.|Escribe a mi hermana.|Llama al taller.|\
    Pon la siguiente canción.|Apúntalo en mis notas.|Enséñame las fotos.|Sigue leyendo.|Abre la segunda.|\
    Ve al principio.|Hazlo más grande.|Cámbialo por esto.|Es lo mismo.|Ve más despacio.|Dime cuándo.|\
    No sé cómo.|Vale, para.|¿Qué hora es?|¿Sale ya el tren?";

fn speaks(language: Language) -> Tongue {
    Tongue::first_of(&[language.code().to_owned()])
}

/// Those that end in another way than `how`.
fn others(how: Ending, sentences: &str, tongue: Tongue) -> Vec<(&str, Ending)> {
    let ended = sentences
        .split('|')
        .map(|sentence| (sentence, ending(sentence, tongue)));
    ended.filter(|(_, ended)| *ended != how).collect()
}

/// A sentence for each thing that `way` stands for in the table, without its last mark and with
/// two other words in front.
fn said(way: &str) -> Vec<String> {
    let with = |begun: &str, word: &str| match word {
        "^" => String::new(),
        "," => format!("{begun},"),
        _ if word.starts_with(needs_no_space) => format!("{begun}{word}"),
        _ => format!("{begun} {word}"),
    };
    way.split(' ').fold(vec!["Kiwi kiwi".to_owned()], |all, one_of| {
        let longer = |begun: &String| one_of.split('|').map(|word| with(begun, word)).collect::<Vec<_>>();
        all.iter().flat_map(longer).collect()
    })
}

fn all_of(ways: &[&str]) -> Vec<String> {
    ways.iter().flat_map(|way| said(way)).collect()
}

#[test]
fn what_comes_last_tells_whether_it_can_be_over() {
    use Ending::*;
    use Language::*;

    let mut wrong = vec![];
    for (how, tongue, sentences) in [
        (
            GoesOn,
            BOTH,
            "|…|?!|Open the mail,|Open the mail:|Open the mail -|Open the mail –",
        ),
        (
            GoesOn,
            BOTH,
            "Open the mail —|\"Open the mail,\"|Open the mail , |Open the.|Open the…|The.|OPEN THE",
        ),
        (
            GoesOn,
            BOTH,
            "Write to Ana and.|This is my.|Show me a.|It was I.|Um.|The one from, uh.",
        ),
        (
            GoesOn,
            BOTH,
            "Abre la.|Es para mi.|Dile que si.|Dame una.|Hazlo tu.|Dáselo a el.|No sé que.",
        ),
        (GoesOn, BOTH, "Quiero el, este.|Busca algo para.|Y luego, eh…"),
        (GoesOn, speaks(Arabic), "افتح البريد،"),
        (GoesOn, speaks(Japanese), "メールを開いて、"),
        (GoesOn, speaks(Chinese), "打开邮件，|打开邮件："),
        (
            OneWord,
            BOTH,
            "Stop.|Stop…|- Stop.|¿Qué?|Um?|Para.|Este.|Ana.|Two.|3.|e-mail",
        ),
        (OneWord, speaks(Korean), "네."),
        (OneWord, speaks(Japanese), "はい。|「はい。」|次へ。|Slack。"),
        (OneWord, speaks(Chinese), "停。|打开。"),
        (
            MayGoOn,
            BOTH,
            "Go to tab 3.|Open Q3.|Go to tab one.|Make that two.|Is it tab 3?|At 5:30.",
        ),
        (
            MayGoOn,
            BOTH,
            "Nos vemos a la una.|Pon la dos.|Write to Ana.|Open Slack.|Open iMessage.",
        ),
        (
            MayGoOn,
            BOTH,
            "Choose plan A.|Find a flight to LA.|Open the mail…|Open the mail...|\"Open the mail…\"",
        ),
        (MayGoOn, speaks(French), "Ouvre l'onglet trois."),
        (MayGoOn, speaks(German), "Öffne Tab 3.|Öffne Tab drei.|Öffne die Mail…"),
        (MayGoOn, speaks(Arabic), "افتح التبويب ٣."),
        (MayGoOn, speaks(Japanese), "タブ三。|タブ3。|開くのはSlack。"),
        (MayGoOn, speaks(Chinese), "打开标签三。|打开Slack。|打开PDF。"),
        (
            Whole,
            BOTH,
            "Open the red one.|If there is one.|\"What is it for?\"|What is it for ?|Who is it for?!",
        ),
        (
            Whole,
            BOTH,
            "Es para mí.|Dile que sí.|Se lo doy a él.|No sé qué.|¿Eso es de él o de?",
        ),
        (Whole, Tongue::ONLY_ENGLISH, "Abre la.|Dile que."),
        (
            Whole,
            speaks(German),
            "Öffne die Mail.|Schreib an Anna.|Open the.|Abre la.",
        ),
        (Whole, speaks(Greek), "Άνοιξε το μέιλ.|Πού είναι το μέιλ;"),
        (Whole, speaks(Arabic), "افتح البريد.|أين البريد؟"),
        (Whole, speaks(Vietnamese), "ĐỦ RỒI|Mở thư đi ạ."),
        (Whole, speaks(Korean), "메일을 열어 줘."),
        (Whole, speaks(Japanese), "いいえ。|メールを開いて。|メールはどこ？"),
        (Whole, speaks(Chinese), "打开邮件。|邮件在哪里？"),
    ] {
        wrong.extend(others(how, sentences, tongue).into_iter().map(|other| (how, other)));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_finished_order_is_whole() {
    for (orders, tongues) in [
        (OVER_IN_ENGLISH, [Tongue::ONLY_ENGLISH, Tongue::ENGLISH, BOTH]),
        (OVER_IN_SPANISH, [Tongue::ONLY_SPANISH, Tongue::SPANISH, BOTH]),
    ] {
        assert!(orders.split('|').count() >= 40);
        for tongue in tongues {
            let held_back = others(Ending::Whole, orders, tongue);
            assert!(held_back.is_empty(), "{held_back:?}");
        }
    }
}

/// They say it of something that was named before. An order with the same word goes on.
#[test]
fn a_verb_can_take_the_small_word_with_it() {
    let over = "Open the file I asked for.|This is the one I am looking for.|It is what I was waiting for.|\
                Find the ticket that I paid for.|Show me what it's for.|Tell me who it’s for.|\
                I know what this is for.|\
                Open the chat with the man I talked to.|She is the one I spoke to.|Find the woman I wrote to.|\
                Show me which folder they belong to.|Play the show I was listening to.|Close it if you want to.|\
                I do it because I have to.|Call the people I work with.|That is what I was thinking of.|\
                Close the tab I am looking at.|Show me where it came from.|This will take a while.";
    let held_back = others(Ending::Whole, over, BOTH);
    assert!(held_back.is_empty(), "{held_back:?}");
    let begun = "Ask for.|Look for.|Wait for.|Pay for.|Talk to.|Speak to.|Write to.|I want to.|We need to.|\
                 Open it with.|Look at.|It is from.|This is for.|Tell me when.";
    let over = others(Ending::GoesOn, begun, BOTH);
    assert!(over.is_empty(), "{over:?}");
}

/// What `brain/instant` knows of a dictation that breaks off. Here "¿eh?" can end a sentence, for
/// it asks, and "the, ah" is not among them: "ah" is in no row.
#[test]
fn a_dictation_breaks_off_with_the_same_words() {
    let broken_off = "Escribe mañana no puedo ir a la.|Escribe un correo a Ana y|Abre la carpeta de…|\
                      Busca vuelos para mi|Busca un regalo para|Type we can move our call to.|Open the|Dile que|\
                      Escribe lo vemos él.|Escribe mañana tengo un, eh.|Escribe te mando el mmm.|\
                      Escribe la semana que viene hacemos el, este.|Type we need to talk about the, um.";
    let over = others(Ending::GoesOn, broken_off, BOTH);
    assert!(over.is_empty(), "{over:?}");
    for said in [
        "Escribe mañana no puedo ir.",
        "Escribe nos vemos a la una.",
        "¿Para quién es el té?",
        "Creo que sí.",
        "Es para ti.",
        "Se lo doy a él.",
        "Quiero este.",
        "Para.",
        "Vale, para.",
        "What is it for?",
        "Zoom in.",
        "Escribe necesitamos más, ¿eh?",
    ] {
        assert_ne!(ending(said, BOTH), Ending::GoesOn, "{said}");
    }
}

#[test]
fn each_language_has_a_row_that_can_be_read() {
    let languages: Vec<Language> = ROWS.iter().map(|row| row.language).collect();
    assert_eq!(languages, Language::ALL);
    for row in &ROWS {
        for way in [row.goes_on, row.over, row.numbers].concat() {
            for word in way.split([' ', '|']) {
                assert!(!word.is_empty() && (lower(word) == word || word == "I"), "{way}");
            }
        }
        assert!(!row.numbers.is_empty(), "{:?}", row.language);
    }
}

#[test]
fn a_sentence_ends_as_the_table_says() {
    for row in &ROWS {
        let tongue = speaks(row.language);
        for said in all_of(row.goes_on) {
            assert_eq!(ending(&format!("{said}."), tongue), Ending::GoesOn, "{said}");
            assert_ne!(ending(&format!("{said}?"), tongue), Ending::GoesOn, "{said}?");
        }
        for said in all_of(row.over) {
            assert_ne!(ending(&format!("{said}."), tongue), Ending::GoesOn, "{said}");
        }
        // As a question, for "una" alone is an article.
        for said in all_of(row.numbers) {
            assert_eq!(ending(&format!("{said}?"), tongue), Ending::MayGoOn, "{said}");
        }
    }
}

#[test]
fn only_the_words_of_what_they_may_speak_count() {
    let [english, spanish, ..] = &ROWS;
    let german = speaks(Language::German);
    for said in all_of(spanish.goes_on) {
        // "A" is a word of both.
        let goes_on = ending(&said, Tongue::ONLY_ENGLISH) == Ending::GoesOn;
        assert_eq!(goes_on, said.ends_with(" a"), "{said}");
        assert_ne!(ending(&said, german), Ending::GoesOn, "{said}");
        assert_eq!(ending(&said, BOTH), Ending::GoesOn, "{said}");
    }
    for said in all_of(english.goes_on) {
        assert_ne!(ending(&said, german), Ending::GoesOn, "{said}");
        for tongue in [BOTH, Tongue::ONLY_SPANISH, Tongue::NEITHER] {
            assert_eq!(ending(&said, tongue), Ending::GoesOn, "{said}");
        }
    }
}
