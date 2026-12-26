//! In each text a `|` stands where one sentence ends and the next begins.

use super::*;
use crate::Language::{self, *};
use crate::text::{lstrip, strip};

/// Two sentences, a question in the middle, a name or a number with a full stop in it, and no
/// mark at all.
const TEXTS: [(Language, &[&str]); 14] = [
    (
        English,
        &[
            "Open the mail.| Find the bill from May.",
            "Open my notes.| Where is the one about the trip?| Read it to me.",
            "Write to Dr. Miller that the train leaves at 7 p.m. and is late.",
            "Move it 3.5 points up.| Then save report.final.pdf on example.com.",
            "open the mail and find the bill from May",
        ],
    ),
    (
        Spanish,
        &[
            "Abre el correo.| Busca la factura de mayo.",
            "Abre mis notas.| ¿Dónde está la del viaje?| Léemela.",
            "Escribe al Sr. García que el tren sale a las 7.30.| Luego cierra.",
            "abre el correo y busca la factura de mayo",
        ],
    ),
    (
        French,
        &[
            "Ouvre le mail.| Cherche la facture de mai.",
            "Ouvre mes notes.| Où est celle du voyage ?| Lis-la-moi.",
            "Envoie un mail à M. Dupont.| Puis installe la version 2.1.",
            "ouvre le mail et cherche la facture de mai",
        ],
    ),
    (
        German,
        &[
            "Öffne die Mail.| Such die Rechnung vom Mai.",
            "Öffne meine Notizen.| Wo ist die von der Reise?| Lies sie vor.",
            "Der Zug fährt am 3. Mai um 7.30 Uhr.| Schreib es auf.",
            "öffne die Mail und such die Rechnung vom Mai",
        ],
    ),
    (
        Italian,
        &[
            "Apri la posta.| Cerca la fattura di maggio.",
            "Apri le note.| Dov'è quella del viaggio?| Leggimela.",
            "Scrivi alla Sig.ra Conti e al Dott. Riva.| Poi installa la versione 2.1.",
            "Guarda a che punto è.| Poi chiudi tutto.",
            "apri la posta e cerca la fattura di maggio",
        ],
    ),
    (
        Portuguese,
        &[
            "Abre o correio.| Procura a fatura de maio.",
            "Abre as notas.| Onde está a da viagem?| Lê para mim.",
            "Escreve à Dra. Lopes que o comboio sai às 7.30.",
            "Vê o que é.| Depois fecha tudo.",
            "abre o correio e procura a fatura de maio",
        ],
    ),
    (
        Dutch,
        &[
            "Open de mail.| Zoek de rekening van mei.",
            "Open mijn notities.| Waar is die van de reis?| Lees hem voor.",
            "Schrijf dhr. De Boer en mevr. Smit.| Het staat op blz. 12.",
            "Ik weet het al.| Installeer versie 2.1.",
            "Zet de muziek uit.| 's Avonds wil ik rust.",
            "open de mail en zoek de rekening van mei",
        ],
    ),
    (
        Polish,
        &[
            "Otwórz pocztę.| Znajdź rachunek z maja.",
            "Otwórz notatki.| Gdzie jest ta o podróży?| Przeczytaj ją.",
            "Pociąg jedzie 3. Maja o 7.30.| Zapisz to.",
            "Napisz do p. Nowak, że spotkanie jest na ul. Długiej.| Potem zadzwoń.",
            "Ustaw budzik na 6.| Potem zgaś światło.",
            "otwórz pocztę i znajdź rachunek z maja",
        ],
    ),
    (
        Greek,
        &[
            "Άνοιξε το μέιλ.| Βρες τον λογαριασμό του Μαΐου.",
            "Άνοιξε τις σημειώσεις.| Πού είναι αυτή για το ταξίδι;| Διάβασέ την.",
            "Πού είναι το μέιλ\u{37e}| Βρες το.",
            "Γράψε στον κ. Νίκο ότι το τρένο φεύγει στις 7.30.",
            "άνοιξε το μέιλ και βρες τον λογαριασμό του Μαΐου",
        ],
    ),
    (
        Arabic,
        &[
            "افتح البريد.| ابحث عن فاتورة مايو.",
            "افتح ملاحظاتي.| أين ملاحظة الرحلة؟| اقرأها لي.",
            "اكتب إلى د. سمير أن القطار يتحرك في 7.30.",
            "افتح البريد وابحث عن فاتورة مايو",
        ],
    ),
    (
        Japanese,
        &[
            "メールを開いて。|五月の請求書を探して。",
            "メモを開いて。|旅行のはどこ？|読んで。",
            "バージョン2.1を入れて。|それから3.5ポイント上げて。",
            "メールを開いて五月の請求書を探して",
        ],
    ),
    (
        Korean,
        &[
            "메일을 열어 줘.| 오월 청구서를 찾아 줘.",
            "메모를 열어 줘.| 여행 메모는 어디 있어?| 읽어 줘.",
            "버전 2.1을 설치해 줘.| 그다음에 report.final.pdf를 열어 줘.",
            "네.| 메일을 열어 줘.",
            "메일을 열고 오월 청구서를 찾아 줘",
        ],
    ),
    (
        Chinese,
        &[
            "打开邮件。|找五月的账单。",
            "打开备忘录。|旅行的那条在哪里？|读给我听。",
            "安装2.1版。|然后打开example.com。",
            "打开邮件找五月的账单",
        ],
    ),
    (
        Vietnamese,
        &[
            "Mở thư.| Tìm hóa đơn tháng năm.",
            "Mở ghi chú.| Cái về chuyến đi ở đâu?| Đọc cho tôi nghe.",
            "Tàu đến TP. Hồ Chí Minh lúc 7.30.| Ghi lại đi.",
            "Khỏi góp ý.| Sửa luôn đi.",
            "mở thư và tìm hóa đơn tháng năm",
        ],
    ),
];

const RULES: [(&str, &[(Language, &str)]); 9] = [
    (
        "a number goes on",
        &[
            (English, "1. Milk"),
            (English, "1. Milk.| 2. Bread."),
            (German, "Wir fahren am 3. Mai.| Schreib es auf."),
            (German, "Mittwoch, 14. Oktober, um 19.30 Uhr."),
            (German, "Der 2. Stock ist leer.| Öffne ein 2. Fenster."),
            (German, "Wir fahren am 24.12. Kommst du mit?"),
            (German, "Öffne Tab 3.| Dann schließ ihn."),
            (German, "Wir fahren um 3.| Dann rufe ich an."),
            (Polish, "Spotkanie jest 15. Sierpnia."),
            (English, "Go to tab 3.| Then close it."),
            (Japanese, "駅で３．５ユーロ払った。"),
            (Japanese, "タブ３。|５時に閉じて。"),
        ],
    ),
    (
        "a name goes on",
        &[
            (English, "J. K. Morrow wrote it.| Find the book."),
            (English, "Open the J. K. Morrow notes."),
            (English, "M. Dupont is on the train."),
            (English, "Write to J. Smith.| Then call Ana."),
            (Spanish, "Escribe a J. García.| Luego llama a Ana."),
            (English, "Open plan B.| Then call Ana."),
            (English, "With a K, not a C.| Save it."),
            (English, "Install the one for C++.| Then call Ana."),
            (English, "Write to MR. Brown and prof. Green.| Then close it."),
            (Spanish, "Escribe a la Srta. Vega y a la Dra. Rubio.| Luego cierra."),
            (French, "Écris à M. Blanc et à Mme. Petit."),
            (German, "Schreib Hr. Vogt.| Dann ruf Fr. Lang an."),
            (Italian, "Chiama la Dott.ssa Riva e la Sig.ra. Conti."),
            (English, "Show me Spain vs. France."),
        ],
    ),
    (
        "a short form goes on",
        &[
            (English, "No. 5 is broken."),
            (English, "No.| Open the mail."),
            (Spanish, "Mira la pág. 12.| Luego cierra."),
            (English, "The train leaves at 3 p.m. Then call Ana."),
            (English, "The U.S. Mail is late."),
            (English, "Call somebody, e.g. Ana."),
            (Spanish, "El tren sale a las 5 p. m. Avisa a Ana."),
            (Spanish, "Busca hoteles en EE.UU. Luego cierra."),
            (
                German,
                "Kauf Obst, z. B. Äpfel, und Brot, z.B. Brezeln.| Schreib es auf.",
            ),
            (German, "Der Zug kommt Montag bzw. Dienstag, ca. 5 Minuten später."),
            (Polish, "Znajdź pociąg do dużego miasta, np. Krakowa."),
            (Dutch, "Zoek een trein naar een stad, bijv. Utrecht."),
            (Portuguese, "Escreve à D. Maria."),
            (Italian, "Il biglietto è mio.| Apri la posta."),
            (German, "Mach es.| Dann öffne die Mail."),
            (English, "Go to example.com.| Install v2.0.| Set it to 3.5.| Save it."),
        ],
    ),
    (
        "a pause ends nothing",
        &[
            (English, "Open the. Mail from Ana."),
            (English, "Um. Open the mail."),
            (English, "What is it for?| Open the mail."),
            (Spanish, "Abre la. Carpeta de los viajes."),
            (Spanish, "Nos vemos él. Lunes en la estación."),
            (Spanish, "El billete es para él.| Mándaselo."),
            (Spanish, "Vale, para.| Abre las notas."),
            (Spanish, "Nos vemos a la una.| Avisa a Ana."),
            (Spanish, "Creo que sí.| Abre el correo."),
        ],
    ),
    (
        "a small letter goes on",
        &[
            (English, "Open the mail… and read it.| Close it…| Go back."),
            (Spanish, "Abre el correo. y busca la factura."),
            (Japanese, "変更を保存して。|mainにはまだ触らないで。"),
            (Korean, "변경을 저장해 줘.| main은 그대로 둬."),
            (Dutch, "Speel dat af.| ’t Is een mooi nummer."),
        ],
    ),
    (
        "wide marks need no space",
        &[
            (Chinese, "开邮件。|找账单。"),
            (Japanese, "開いて！？|探して。"),
            (Chinese, "打开Slack。|找账单。"),
            (English, "Open it.Then close it."),
        ],
    ),
    (
        "a quote and a bracket close",
        &[
            (Japanese, "「はい。」と送って。"),
            (Chinese, "他写“好的。”然后走了。"),
            (Chinese, "打开邮件。|“账单”在哪里？"),
            (Korean, "\"네.\"라고 보내 줘."),
            (Arabic, "اكتب «نعم.» ثم أرسلها."),
            (English, "He wrote \"Open it.\"| Then he left."),
            (English, "He wrote \"Open it.\" and left."),
            (English, "(Open the mail.)| Find the bill."),
            (German, "Er schrieb „Öffne sie.“| Dann ging er."),
            (German, "»Öffne sie.«| »Gut.«"),
            (French, "Écris « Oui. »| Puis envoie-le."),
            (French, "Écris « Oui. » et envoie-le."),
            (Greek, "Τι είναι «αυτό»;| Άνοιξέ το."),
        ],
    ),
    (
        "what has no word belongs to the one before it",
        &[
            (English, "Open the mail. …| Find the bill."),
            (English, "… Open the mail."),
            (English, "Open the mail. —"),
            (English, "Where is it?!| Open the mail!!| Read it."),
            (English, "..."),
        ],
    ),
    (
        "a semicolon ends nothing but in Greek",
        &[(English, "Open the mail; Read it."), (Greek, "Το Slack; Κλείσ' το.")],
    ),
];

/// Nobody says them.
const ODD: [&str; 16] = [
    "",
    " ",
    "?!",
    " … ",
    ". .",
    "« »",
    "「」。",
    "'t",
    "¿?",
    "\u{a0}",
    "🙂. 🙂",
    "。。",
    "．５",
    "J. K.",
    "«.»",
    "A\u{301}. B",
];

fn speaks(language: Language) -> Tongue {
    Tongue::first_of(&[language.code().to_owned()])
}

/// All of the tables, without their `|`.
fn every_text() -> impl Iterator<Item = (Language, String)> {
    let by_language = TEXTS
        .iter()
        .flat_map(|(language, texts)| texts.iter().map(move |text| (*language, *text)));
    let by_rule = RULES.iter().flat_map(|(_, texts)| texts.iter().copied());
    let odd = ODD.map(|text| (English, text));
    let marked = by_language.chain(by_rule).chain(odd);
    marked.map(|(language, text)| (language, text.replace('|', "")))
}

/// How a text is cut, where that is not as it is marked.
fn cut_wrong((language, marked): (Language, &str)) -> Option<String> {
    let right: Vec<&str> = marked.split('|').map(strip).collect();
    let cut = sentences(&marked.replace('|', ""), speaks(language)).join("|");
    (cut != right.join("|")).then_some(cut)
}

#[test]
fn a_text_is_cut_where_a_sentence_ends_in_each_language() {
    let languages: Vec<Language> = TEXTS.iter().map(|(language, _)| *language).collect();
    assert_eq!(languages, Language::ALL);
    let mut wrong = vec![];
    for (language, texts) in TEXTS {
        assert!(texts.len() >= 4, "{language:?}");
        wrong.extend(texts.iter().filter_map(|text| cut_wrong((language, *text))));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_mark_ends_nothing_where_the_sentence_goes_on() {
    let mut wrong = vec![];
    for (rule, texts) in RULES {
        wrong.extend(texts.iter().filter_map(|text| Some((rule, cut_wrong(*text)?))));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn without_a_word_there_is_no_sentence() {
    assert_eq!(sentences(" \n", Tongue::UNKNOWN), Vec::<&str>::new());
}

/// While somebody talks, a sentence is handed over once the next one has begun. The model ends
/// whatever it hears with a full stop.
#[test]
fn what_is_over_stays_as_it_is_when_more_words_come() {
    for (language, all) in every_text() {
        let whole = sentences(&all, speaks(language));
        for (at, _) in all.match_indices(' ') {
            let heard = all[..at].trim_end_matches(|c: char| !is_of_a_word(c)).to_owned() + ".";
            let so_far = sentences(&heard, speaks(language));
            let (_, over) = so_far.split_last().expect("a full stop is a sentence, too");
            assert!(
                whole.starts_with(over),
                "{heard}: {over:?} was over, and then {whole:?}"
            );
        }
    }
}

/// Whatever the text is, also where it breaks off.
#[test]
fn the_sentences_are_the_text_without_the_space_between_them() {
    for (language, all) in every_text() {
        let ends = all.char_indices().map(|(at, _)| at).chain([all.len()]);
        for text in ends.map(|end| &all[..end]) {
            let mut rest = text;
            for sentence in sentences(text, speaks(language)) {
                assert!(
                    !sentence.is_empty() && strip(sentence) == sentence,
                    "{text}: {sentence:?}"
                );
                let after = lstrip(rest).strip_prefix(sentence);
                rest = after.unwrap_or_else(|| panic!("{text}: {sentence:?} comes out of its place"));
            }
            assert_eq!(strip(rest), "", "{text}");
        }
    }
}

#[test]
fn chinese_and_japanese_signs_need_no_space() {
    assert!("開いて、メール。邮件？".chars().all(needs_no_space));
    assert!(!"Mail é ж 메일 بريد . ?".chars().any(needs_no_space));
}
