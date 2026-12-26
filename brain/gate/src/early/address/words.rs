//! The words of an address on a site that nobody knows: those that only show something, and those that act. Nobody can
//! list all that a site does, so what may is a list, word by word. The words that act are only for what is written
//! freely, a title or the name of a place on a page: there each of them is a no.

use std::sync::LazyLock;

use regex::Regex;

use crate::linear::any_word;
use crate::words::risky;

/// Parts of a path, each a whole one.
const SHOWS: &str = "about help docs doc documentation guide guides manual handbook blog news article articles story \
     stories pricing prices plans features product products category categories tag tags topic topics learn tutorial \
     tutorials reference examples faq faqs contact team jobs careers press company support wiki map maps weather \
     forecast sports culture opinion business technology science world latest trending popular events calendar schedule \
     timetable timetables menu index home overview terms privacy legal sitemap gallery photos videos music books recipes \
     recipe index.html \
     ayuda precios noticias articulos contacto empresa equipo empleo eventos calendario horarios mapa recetas tiempo \
     cultura deportes economia tecnologia ciencia mundo";

/// Parts of a host: machines that are there to do something, or to count who came by which link.
const MACHINES: &str = "login signin signup sign auth oauth sso id account accounts secure pay payment payments checkout \
     cart order orders unsubscribe optout logout signout api hook hooks webhook webhooks click clicks track tracking trk \
     link links go redirect r l t u e email mail join meet call invite confirm verify activate vote approve admin";

/// A row for each meaning, with the forms that an address uses in English, Spanish, French, German, Italian,
/// Portuguese, Dutch and Polish. Whole words without accents: "ü" is "ue" or "u". Two words may be written as one.
///
/// A form that is a small word in another of these languages is not here, or no title in that one would be left: "para"
/// stops something in Spanish and is "for", "comment" is "how" in French.
const ACTS: &[&str] = &[
    // Log out, sign out
    "log ?out|log ?off|sign ?out|sign ?off|cerrar ?sesion|cierra ?sesion|cierre de sesion|desconectar|deconnecter|\
     deconnectez|deconnexion|abmelden|abmeldung|ausloggen|disconnetti|disconnettersi|terminar ?sessao|encerrar ?sessao|\
     uitloggen|afmelden|wyloguj|wylogowac|wylogowanie",
    // Log in, sign in
    "log ?in|log ?on|sign ?in|sign ?on|iniciar ?sesion|inicia ?sesion|inicio de sesion|acceder|accede|acceso|connecter|\
     connectez|connexion|anmelden|anmeldung|einloggen|accedi|accedere|accesso|iniciar ?sessao|entrar|acessar|aceder|\
     inloggen|aanmelden|zaloguj|zalogowac|logowanie",
    "unsubscribe|unsubscription|opt ?out|baja|desuscribir|desuscribirse|desabonner|desabonnez|desabonnement|\
     desinscrire|desinscription|abbestellen|abbestellung|austragen|disiscriviti|disiscriversi|disiscrizione|\
     descadastrar|desinscrever|uitschrijven|uitschrijving|wypisz|wypisac|rezygnuj|zrezygnuj|rezygnacja",
    "delete|deletion|erase|destroy|purge|wipe|borrar|borra|eliminar|elimina|suprimir|supprimer|supprime|supprimez|\
     suppression|effacer|effacez|loeschen|loschen|loesche|losche|loeschung|loschung|eliminare|cancella|cancellare|\
     apagar|apague|excluir|exclua|verwijderen|verwijder|usun|usunac|skasuj|skasowac",
    "remove|removal|quitar|quita|retirar|retira|retirer|retirez|enlever|enlevez|entfernen|entferne|rimuovi|rimuovere|\
     remover|remova|weghalen|usun|usunac",
    "cancel|cancellation|abort|cancelar|cancela|cancelacion|anular|anula|anulacion|annuler|annule|annulez|annulation|\
     resilier|resiliation|abbrechen|stornieren|storniere|stornierung|kuendigen|kundigen|kuendigung|kundigung|absagen|\
     annulla|annullare|annullamento|disdici|disdire|disdetta|cancele|cancelamento|annuleren|annuleer|annulering|\
     opzeggen|opzegging|anuluj|anulowac|anulowanie|odwolaj",
    "confirm|confirmation|confirmar|confirma|confirmacion|confirmer|confirmez|bestaetigen|bestatigen|bestaetige|\
     bestatige|bestaetigung|bestatigung|conferma|confermare|confirme|confirmacao|bevestigen|bevestig|bevestiging|\
     potwierdz|potwierdzic|potwierdzenie",
    "accept|agree|consent|aceptar|acepta|accepter|acceptez|akzeptieren|akzeptiere|annehmen|zustimmen|accetta|accettare|\
     aceitar|aceita|accepteren|accepteer|akceptuj|zaakceptuj|akceptowac",
    "approve|approval|authorize|authorise|aprobar|aprueba|autorizar|autoriza|approuver|approuvez|autoriser|genehmigen|\
     genehmige|freigeben|approva|approvare|autorizzare|aprovar|aprove|goedkeuren|goedkeuring|zatwierdz|zatwierdzic",
    "reject|deny|refuse|rechazar|rechaza|rejeter|rejetez|refuser|refusez|ablehnen|zurueckweisen|zuruckweisen|rifiuta|\
     rifiutare|respingi|respingere|rejeitar|rejeite|recusar|recuse|afwijzen|afkeuren|odrzuc|odrzucic",
    "decline|dismiss|declinar|declina|decliner|declinez|absagen|declinare|weigeren|weiger|odmow|odmowic",
    "verify|verification|validate|validation|verificar|verifica|verificacion|validar|verifier|verifiez|valider|validez|\
     verifizieren|verifizierung|ueberpruefen|uberprufen|verificare|validare|verifique|verificacao|verifieren|verifieer|\
     verificatie|zweryfikuj|weryfikuj|weryfikacja",
    "activate|activation|activar|activa|activacion|activer|activez|aktivieren|aktiviere|aktivierung|freischalten|\
     attiva|attivare|attivazione|ativar|ative|ativacao|activeren|activeer|activatie|aktywuj|aktywowac|aktywacja",
    "deactivate|deactivation|desactivar|desactiva|desactivacion|desactiver|desactivez|deaktivieren|deaktiviere|\
     deaktivierung|disattiva|disattivare|desativar|desative|desativacao|deactiveren|deactiveer|dezaktywuj|dezaktywowac",
    "enable|habilitar|habilita|activer|aktivieren|abilita|abilitare|habilite|inschakelen|wlacz|wlaczyc",
    "disable|deshabilitar|deshabilita|inhabilitar|desactiver|deaktivieren|disabilita|disabilitare|desabilitar|\
     desabilite|uitschakelen|wylacz|wylaczyc",
    "turn ?on|switch ?on|power ?on|encender|enciende|allumer|allumez|einschalten|anschalten|accendi|accendere|ligar|\
     ligue|aanzetten|wlacz|wlaczyc",
    "turn ?off|switch ?off|power ?off|shut ?down|apagar|apaga|eteindre|eteignez|ausschalten|abschalten|spegni|spegnere|\
     desligar|desligue|uitzetten|wylacz|wylaczyc",
    "start|begin|launch|boot|empezar|empieza|iniciar|inicia|arrancar|arranca|demarrer|demarrez|commencer|commencez|\
     starten|starte|avvia|avviare|inizia|iniziare|inicie|comecar|rozpocznij|zacznij|uruchom|uruchomic",
    "stop|halt|pause|parar|detener|deten|arreter|arretez|stoppen|stoppe|anhalten|ferma|fermare|arresta|arrestare|\
     interrompi|pare|zatrzymaj|zatrzymac",
    "restart|reboot|resume|retry|rerun|reiniciar|reinicia|redemarrer|redemarrez|relancer|relancez|neu ?starten|neustart|\
     riavvia|riavviare|reinicie|herstarten|herstart|zrestartuj|restartuj",
    "reset|restore|revert|undo|rollback|restablecer|restablece|restaurar|reinitialiser|reinitialisez|zuruecksetzen|\
     zurucksetzen|reimposta|reimpostare|ripristina|ripristinare|azzera|azzerare|redefinir|redefina|resetten|zresetuj|\
     resetuj",
    "run|execute|exec|ejecutar|ejecuta|executer|executez|lancer|lancez|ausfuehren|ausfuhren|esegui|eseguire|executar|\
     uitvoeren|wykonaj|wykonac",
    "trigger|dispatch|disparar|dispara|desencadenar|declencher|declenchez|ausloesen|auslosen|innesca|innescare|acionar|\
     acione|activeren|wyzwol|wywolaj",
    // Deploy, and build
    "deploy|deployment|build|rebuild|desplegar|despliega|despliegue|deployer|deploiement|bereitstellen|ausrollen|\
     distribuisci|distribuire|implantar|uitrollen|wdroz|wdrozyc",
    "vote|upvote|downvote|rate|votar|vota|voto|voter|votez|abstimmen|abstimmung|votare|stemmen|stem|glosuj|zaglosuj|\
     glosowac|glosowanie",
    "like|unlike|favorite|favourite|me ?gusta|j ?aime|aimer|gefaellt ?mir|gefallt ?mir|mi ?piace|curtir|curta|\
     vind ik leuk|polub",
    "follow|seguir|sigue|siguenos|suivre|suivez|folgen|segui|seguire|seguici|siga|volgen|volg|obserwuj|sledz",
    "unfollow|dejar de seguir|ne plus suivre|entfolgen|smetti di seguire|deixar de seguir|ontvolgen|ontvolg|\
     przestan obserwowac",
    "join|enroll|enrol|attend|rsvp|unirse|unete|apuntarse|apuntate|asistir|participar|participa|rejoindre|rejoignez|\
     participer|participez|beitreten|mitmachen|teilnehmen|teilnahme|unisciti|partecipa|partecipare|participe|deelnemen|\
     meedoen|dolacz|dolaczyc",
    "invite|invitation|invitar|invita|invitacion|inviter|invitez|einladen|einladung|invitare|invito|convidar|convide|\
     convite|uitnodigen|uitnodiging|zapros|zaprosic|zaproszenie",
    "call|callback|dial|llamar|llama|llamada|appeler|appelez|appel|anrufen|anruf|chiama|chiamare|chiamata|chamar|chame|\
     chamada|bellen|bel|zadzwon|dzwon",
    "book|booking|rebook|reservar|reserva|reserver|reservez|buchen|buche|buchung|prenota|prenotare|prenotazione|boeken|\
     boek|boeking|zarezerwuj",
    "reserve|reservation|reservations|reservas|reservieren|reserviere|reservierung|riserva|riservare|reserveren|\
     reserveer|reservering|rezerwuj|rezerwacja",
    "order|orders|reorder|preorder|pedir|pide|pedido|encargar|commander|commandez|commande|bestellen|bestelle|\
     bestellung|ordina|ordinare|ordine|encomendar|encomenda|bestel|bestelling|zamow|zamowic|zamowienie",
    "buy|purchase|comprar|compra|acheter|achetez|achat|kaufen|kaufe|kauf|comprare|acquista|acquistare|acquisto|compre|\
     kopen|koop|kup|kupic|zakup",
    "pay|payment|payments|refund|transfer|pagar|paga|pago|payer|payez|paiement|bezahlen|bezahle|zahlen|zahlung|pagare|\
     pagamento|pague|betalen|betaal|betaling|zaplac|zaplacic|platnosc",
    "cart|carrito|panier|warenkorb|einkaufswagen|carrello|carrinho|winkelwagen|koszyk",
    "basket|cesta|cesto|panier|warenkorb|winkelmandje|winkelmand|koszyk",
    "check ?out|finalizar|finaliza|caisse|kasse|cassa|finalize|afrekenen|kasa",
    "donate|donation|donar|dona|donacion|faire un don|spenden|spende|donare|donazione|doar|doacao|doneren|doneer|\
     donatie|wesprzyj|wplac",
    "add|append|insert|anadir|anade|agregar|agrega|ajouter|ajoutez|hinzufuegen|hinzufugen|aggiungi|aggiungere|adicionar|\
     adicione|toevoegen|dodaj|dodac",
    "save|bookmark|guardar|guarda|salvar|salva|enregistrer|enregistrez|sauvegarder|sauvegardez|speichern|speichere|\
     salvare|salve|opslaan|bewaren|bewaar|zapisz|zapisac",
    "set|configure|establecer|establece|configurar|configura|definir|definissez|regler|einstellen|festlegen|imposta|\
     impostare|configurare|defina|instellen|ustaw|ustawic",
    "change|modify|rename|cambiar|cambia|modificar|modifica|changer|changez|modifier|modifiez|aendern|andern|aendere|\
     wechseln|cambiare|modificare|mudar|mude|alterar|altere|wijzigen|wijzig|veranderen|zmien|zmienic",
    "edit|editar|edita|editer|editez|bearbeiten|bearbeite|modificare|edite|bewerken|bewerk|edytuj|edytowac",
    "create|generate|crear|crea|creer|creez|erstellen|erstelle|anlegen|creare|criar|crie|aanmaken|utworz|utworzyc|stworz",
    "apply|aplicar|aplica|solicitar|solicita|appliquer|appliquez|postuler|postulez|anwenden|bewerben|beantragen|applica|\
     applicare|candidati|aplique|candidatar|toepassen|solliciteren|aanvragen|zastosuj|aplikuj",
    "register|registration|sign ?up|registrar|registrarse|registrate|registro|inscribirse|inscribete|inscripcion|\
     inscrire|inscrivez|inscription|registrieren|registriere|registrierung|registrati|registrare|registrazione|\
     iscriviti|iscrizione|registar|registre|cadastrar|cadastre|cadastro|registreren|registreer|registratie|inschrijven|\
     inschrijving|zarejestruj|rejestruj|rejestracja",
    "subscribe|subscription|opt ?in|suscribir|suscribirse|suscribete|suscripcion|abonner|abonnez|abonnement|souscrire|\
     abonnieren|abonniere|abbonati|abbonarsi|abbonamento|assinar|assine|subscrever|inscrever|abonneren|abonneer|\
     subskrybuj|subskrypcja",
    "renew|renewal|extend|renovar|renueva|renovacion|renouveler|renouvelez|renouvellement|verlaengern|verlangern|\
     verlaengerung|verlangerung|erneuern|rinnova|rinnovare|rinnovo|renove|renovacao|verlengen|verleng|vernieuwen|odnow|\
     odnowic|przedluz",
    "upgrade|downgrade|mejorar|mejora|mise a niveau|mettre a niveau|aufruesten|aufrusten|hochstufen|potenzia|upgraden|\
     ulepsz",
    "claim|reclamar|reclama|reclamer|reclamez|beanspruchen|einfordern|rivendica|rivendicare|richiedi|richiedere|\
     reivindicar|claimen|opeisen|odbierz",
    "redeem|exchange|canjear|canjea|echanger|echangez|einloesen|einlosen|riscatta|riscattare|resgatar|resgate|\
     inwisselen|verzilveren|zrealizuj|wymien",
    "download|export|import|descargar|descarga|telecharger|telechargez|telechargement|herunterladen|runterladen|scarica|\
     scaricare|baixar|baixe|descarregar|downloaden|pobierz|pobrac|sciagnij",
    "install|uninstall|instalar|instala|desinstalar|installer|installez|installieren|installiere|installa|installare|\
     instale|installeren|installeer|zainstaluj|instaluj",
    "update|refresh|sync|actualizar|actualiza|actualizacion|mettre a jour|mise a jour|actualiser|actualisez|\
     aktualisieren|aktualisiere|aktualisierung|aggiorna|aggiornare|aggiornamento|atualizar|atualize|atualizacao|\
     bijwerken|updaten|zaktualizuj|aktualizuj|aktualizacja",
    "send|resend|forward|reply|notify|enviar|envia|mandar|manda|envoyer|envoyez|envoi|senden|sende|absenden|schicken|\
     abschicken|versenden|invia|inviare|mandare|spedisci|envie|verzenden|versturen|verstuur|sturen|stuur|wyslij|wyslac",
    "post|repost|tweet|postear|comentar|postez|commenter|posten|kommentieren|commenta|commentare|postar|plaatsen|\
     zamiesc|skomentuj",
    "publish|unpublish|publicar|publica|publier|publiez|veroeffentlichen|veroffentlichen|pubblica|pubblicare|publique|\
     publiceren|publiceer|opublikuj|publikuj",
    "share|compartir|comparte|partager|partagez|teilen|condividi|condividere|compartilhar|compartilhe|partilhar|\
     partilhe|delen|udostepnij|udostepnic",
    "submit|submission|entregar|entrega|soumettre|soumettez|einreichen|abgeben|inviare|submeter|submeta|indienen|\
     przeslij|przeslac|zloz",
    "close|cerrar|cierra|fermer|fermez|schliessen|schliesse|chiudi|chiudere|fechar|feche|sluiten|sluit|zamknij|zamknac",
    "end|finish|terminar|termina|acabar|acaba|terminer|terminez|finir|finissez|beenden|beende|terminare|finire|encerrar|\
     encerre|beeindigen|beeindig|zakoncz|zakonczyc",
    "leave|withdraw|abandonar|abandona|dejar|quitter|quittez|verlassen|austreten|lascia|lasciare|abbandona|abbandonare|\
     deixar|deixe|verlaten|opusc|opuscic",
    "exit|salir|sortir|sortez|verlassen|esci|uscire|sair|afsluiten|wyjdz|wyjsc",
    "quit|kill|terminate|salir|quitter|beenden|esci|sair|afsluiten|zakoncz",
    "clear|flush|limpiar|limpia|nettoyer|nettoyez|bereinigen|pulisci|pulire|limpar|limpe|leegmaken|wyczysc|czysc",
    "empty|vaciar|vacia|vider|videz|leeren|leere|svuota|svuotare|esvaziar|esvazie|leegmaken|oproznij|oproznic",
    "lock|block|bloquear|bloquea|verrouiller|verrouillez|bloquer|bloquez|sperren|sperre|verriegeln|abschliessen|blocca|\
     bloccare|bloqueie|trancar|vergrendelen|vergrendel|zablokuj|zablokowac",
    "unlock|unblock|desbloquear|desbloquea|deverrouiller|deverrouillez|debloquer|debloquez|entsperren|entsperre|\
     aufschliessen|sblocca|sbloccare|desbloqueie|destrancar|ontgrendelen|ontgrendel|odblokuj|odblokowac",
    "open|reopen|abrir|abre|ouvrir|ouvrez|oeffnen|offnen|oeffne|offne|apri|aprire|abra|openen|otworz|otworzyc",
];

pub(super) fn shows(part: &str) -> bool {
    SHOWS.split(' ').any(|word| word == part)
}

pub(super) fn is_a_machine(part: &str) -> bool {
    MACHINES.split(' ').any(|word| word == part)
}

/// A word in it acts, or the gate would ask about a button of that name. `text`: words with a space between them.
pub(super) fn acts(text: &str) -> bool {
    static ACT: LazyLock<Regex> = LazyLock::new(|| any_word(&ACTS.join("|")));
    ACT.is_match(text) || risky(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_that_acts_does_so_in_each_language() {
        for text in [
            "log out|logout|sign out|signout|sign in|signin|log in|login|unsubscribe|delete|remove|cancel|confirm|accept",
            "approve|reject|decline|verify|activate|deactivate|enable|disable|turn on|turn off|start|stop|restart|reset",
            "run|trigger|deploy|vote|like|follow|unfollow|join|invite|call|book|reserve|order|buy|pay|cart|basket",
            "checkout|donate|add|save|set|change|edit|create|apply|register|subscribe|renew|upgrade|claim|redeem",
            "download|install|update|send|post|publish|share|submit|close|end|leave|exit|quit|clear|empty|lock|unlock|open",
            // Log out, unsubscribe, cancel, confirm, vote, buy and delete
            "cerrar sesion|baja|cancelar|confirmar|votar|comprar|borrar",
            "deconnexion|desabonner|annuler|confirmer|voter|acheter|supprimer",
            "abmelden|abbestellen|kuendigen|kundigen|bestaetigen|bestatigen|abstimmen|kaufen|loeschen|loschen",
            "disconnetti|disiscriviti|annulla|conferma|vota|acquista|elimina",
            "sair|descadastrar|cancelar|confirmar|votar|comprar|excluir",
            "uitloggen|uitschrijven|annuleren|bevestigen|stemmen|kopen|verwijderen",
            "wyloguj|wypisz|anuluj|potwierdz|glosuj|kup|usun",
        ] {
            for word in text.split('|') {
                for text in [word.to_owned(), format!("the {word} of trains"), word.to_uppercase()] {
                    assert!(acts(&text), "{text}");
                }
            }
        }
    }

    #[test]
    fn it_counts_only_as_a_whole_word() {
        for text in [
            "the postcards of an old railway town",
            "a bookshop beside the station",
            "an orderly town of settlers",
            "the log of an old train",
            "consejos para viajar en tren",
            "comment voyager en train de nuit",
            "was reisende wissen",
            "",
        ] {
            assert!(!acts(text), "{text}");
        }
    }

    #[test]
    fn a_word_that_shows_does_not_act() {
        for word in SHOWS.split(' ') {
            assert!(shows(word) && !acts(word), "{word}");
        }
        for part in ["", " ", "logout", "about help", "About", "index", "index.htm"] {
            assert_eq!(shows(part), part == "index", "{part}");
        }
    }

    /// What is looked up in them is of ASCII, so nobody would ever find a form with an accent.
    #[test]
    fn the_tables_are_in_small_letters_without_accents() {
        let words = ACTS.iter().flat_map(|row| row.split('|'));
        for word in words.chain(SHOWS.split(' ')).chain(MACHINES.split(' ')) {
            let is_plain = word.bytes().all(|b| b.is_ascii_lowercase() || b" ?.".contains(&b));
            assert!(is_plain && !word.is_empty() && word.trim() == word, "{word:?}");
        }
    }
}
