//! What is known of a program by its id, before it comes up while the user still talks. Its name can be anything.

use dardo_text::text::lower;

/// These open, and nothing more comes of it. Nobody can finish a list of those that do their work by being started, so
/// whatever is not here waits. Left out on purpose: each chat, for what was written last in it counts as read then, and
/// whatever turns on the camera, records, matches files with another place or loads them, changes the network, runs
/// scripts or machines of its own, lets others in, or is a game.
const MAY_START: [&str; 119] = [
    "com.apple.activitymonitor",
    "com.apple.addressbook",
    "com.apple.appstore",
    "com.apple.automator",
    "com.apple.calculator",
    "com.apple.clock",
    "com.apple.console",
    "com.apple.dictionary",
    "com.apple.diskutility",
    "com.apple.dt.xcode",
    "com.apple.finalcut",
    "com.apple.finder",
    "com.apple.findmy",
    "com.apple.fontbook",
    "com.apple.freeform",
    "com.apple.garageband10",
    "com.apple.home",
    "com.apple.ibooksx",
    "com.apple.ical",
    "com.apple.imovieapp",
    "com.apple.iwork.keynote",
    "com.apple.iwork.numbers",
    "com.apple.iwork.pages",
    "com.apple.keychainaccess",
    "com.apple.logic10",
    "com.apple.mail",
    "com.apple.maps",
    "com.apple.music",
    "com.apple.news",
    "com.apple.notes",
    "com.apple.passwords",
    "com.apple.photos",
    "com.apple.podcasts",
    "com.apple.preview",
    "com.apple.quicktimeplayerx",
    "com.apple.reminders",
    "com.apple.safari",
    "com.apple.screensharing",
    "com.apple.scripteditor2",
    "com.apple.shortcuts",
    "com.apple.stickies",
    "com.apple.stocks",
    "com.apple.systempreferences",
    "com.apple.terminal",
    "com.apple.textedit",
    "com.apple.tv",
    "com.apple.voicememos",
    "com.apple.weather",
    "app.zen-browser.zen",
    "co.zeit.hyper",
    "com.1password.1password",
    "com.adobe.acrobat.pro",
    "com.adobe.illustrator",
    "com.adobe.photoshop",
    "com.adobe.reader",
    "com.anthropic.claudefordesktop",
    "com.bitwarden.desktop",
    "com.bohemiancoding.sketch3",
    "com.brave.browser",
    "com.canva.canvadesktop",
    "com.colliderli.iina",
    "com.culturedcode.thingsmac",
    "com.duckduckgo.macos.browser",
    "com.figma.desktop",
    "com.flexibits.fantastical2.mac",
    "com.github.githubclient",
    "com.github.wez.wezterm",
    "com.google.android.studio",
    "com.google.chrome",
    "com.google.chrome.beta",
    "com.google.chrome.canary",
    "com.google.chrome.dev",
    "com.googlecode.iterm2",
    "com.jetbrains.clion",
    "com.jetbrains.datagrip",
    "com.jetbrains.goland",
    "com.jetbrains.intellij",
    "com.jetbrains.intellij.ce",
    "com.jetbrains.phpstorm",
    "com.jetbrains.pycharm",
    "com.jetbrains.pycharm.ce",
    "com.jetbrains.rider",
    "com.jetbrains.rubymine",
    "com.jetbrains.rustrover",
    "com.jetbrains.webstorm",
    "com.kagi.kagimacos",
    "com.linear",
    "com.microsoft.edgemac",
    "com.microsoft.excel",
    "com.microsoft.onenote.mac",
    "com.microsoft.outlook",
    "com.microsoft.powerpoint",
    "com.microsoft.vscode",
    "com.microsoft.vscodeinsiders",
    "com.microsoft.word",
    "com.mitchellh.ghostty",
    "com.openai.chat",
    "com.operasoftware.opera",
    "com.postmanlabs.mac",
    "com.spotify.client",
    "com.sublimetext.3",
    "com.sublimetext.4",
    "com.tinyapp.tableplus",
    "com.todesktop.230313mzl4w4u92",
    "com.todoist.mac.todoist",
    "com.vivaldi.vivaldi",
    "company.thebrowser.browser",
    "company.thebrowser.dia",
    "dev.warp.warp-stable",
    "dev.zed.zed",
    "md.obsidian",
    "net.kovidgoyal.kitty",
    "net.shinyfrog.bear",
    "notion.id",
    "org.alacritty",
    "org.chromium.chromium",
    "org.mozilla.firefox",
    "org.mozilla.firefoxdeveloperedition",
    "org.videolan.vlc",
];
/// They come up with the chat that was open last. What is new in it counts as read then, and the other person sees that.
const CHATS: [&str; 16] = [
    "com.apple.mobilesms",
    "com.apple.facetime",
    "net.whatsapp.whatsapp",
    "org.telegram.desktop",
    "ru.keepcoder.telegram",
    "org.whispersystems.signal-desktop",
    "com.tinyspeck.slackmacgap",
    "com.microsoft.teams",
    "com.microsoft.teams2",
    "com.hnc.discord",
    "com.facebook.archon",
    "com.linecorp.line",
    "com.kakao.kakaotalkmac",
    "com.tencent.xinwechat",
    "com.viber.osx",
    "us.zoom.xos",
];

/// A chat can be a page, too, in a tab or in a window of its own. Whatever has one of these in its name is taken for one:
/// a page that only tells about it waits as well, and that does no harm.
const CHATS_BY_NAME: [&str; 10] = [
    "whatsapp",
    "telegram",
    "messenger",
    "slack",
    "discord",
    "microsoft teams",
    "google chat",
    "google messages",
    "instagram",
    "wechat",
];

/// While they still talk.
pub fn may_start(id: &str) -> bool {
    MAY_START.contains(&&*lower(id))
}

pub fn is_chat(id: &str) -> bool {
    CHATS.contains(&&*lower(id))
}

/// `name`: that of a program, a tab or a window.
pub fn is_called_a_chat(name: &str) -> bool {
    let name = lower(name);
    CHATS_BY_NAME.iter().any(|chat| name.contains(chat))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn each_id_stands_in_one_of_the_lists_once_and_in_small_letters() {
        let mut seen = BTreeSet::new();
        for id in MAY_START.into_iter().chain(CHATS) {
            assert!(seen.insert(id), "{id} is there twice");
            assert_eq!(id, lower(id));
            assert_ne!(may_start(id), is_chat(id), "{id}");
        }
    }

    #[test]
    fn capital_letters_make_no_other_program_of_it() {
        for id in ["com.apple.Notes", "com.google.Chrome", "COM.APPLE.MAPS"] {
            assert!(may_start(id) && !is_chat(id), "{id}");
        }
        for id in ["com.apple.MobileSMS", "net.whatsapp.WhatsApp", "com.hnc.Discord"] {
            assert!(is_chat(id) && !may_start(id), "{id}");
        }
    }

    #[test]
    fn a_page_is_a_chat_by_what_stands_in_its_name() {
        for name in [
            "(2) WhatsApp",
            "trips (Channel) - Trains - Slack",
            "Chat | Microsoft Teams",
        ] {
            assert!(is_called_a_chat(name), "{name}");
        }
        for name in ["Trains to Lisbon", "Inbox (3)", "Our teams", ""] {
            assert!(!is_called_a_chat(name), "{name}");
        }
    }

    #[test]
    fn whatever_only_begins_or_ends_like_one_of_them_is_known_to_nobody() {
        for id in [
            // A page that was put into the Dock, and may play a film.
            "com.apple.Safari.WebApp.1",
            "com.google.Chrome.app.example",
            "com.apple",
            "org.example.com.apple.notes",
            "Notes",
            "",
        ] {
            assert!(!may_start(id) && !is_chat(id), "{id}");
        }
    }

    #[test]
    fn what_does_its_work_by_being_started_is_in_no_list() {
        for id in [
            "com.apple.PhotoBooth",
            "com.apple.MigrateAssistant",
            "com.obsproject.obs-studio",
            "com.getdropbox.dropbox",
            "com.docker.docker",
            "org.m0k.transmission",
        ] {
            assert!(!may_start(id) && !is_chat(id), "{id}");
        }
    }
}
