//! The sites that are known, and which of their pages only show themselves. Nobody can list all that a site does by
//! being asked for a page, so this is a list of what may: anything else on a site that stands here is a no, but for its
//! home page. Data only: `address.rs` reads it.
//!
//! Whoever adds a site writes one row, its hosts and then its pages, and an address for each page in
//! `tests/fixtures/early-pages`. A page belongs here only if it does nothing by being asked for, also for somebody who
//! is signed in, and also a second time.
//!
//! Hosts have a space between them. `[www.]` is there or not, `a.com|co.uk` is `a.com` and `a.co.uk`, `*` is any one
//! part, and `WIKI` one of 2 to 12 letters or hyphens, as the languages of an encyclopedia have it.
//!
//! A page is `/path ? names # places`. Its path and its places are compared part by part, and capitals count:
//! - `a|b` is one of these words, and `N` a number of 12 digits at most.
//! - `*` is any one part of 100 letters at most, `@*` one that begins so, and `**` is all that follows, 12 parts at
//!   most. No colon is in them.
//! - `LANGUAGE` and `TITLE` are as on a site that nobody knows, `VIDEO` is one of eleven signs, and `OWNER` is nothing
//!   that GitHub uses itself.
//!
//! In the query only the `names` may stand, each once, with a value of 400 letters at most that holds no address and no
//! secret. `view=cm` has to be there, and just so. The value of `q!` must not lead on to another site.
//!
//! Behind the page there may be a place as on a site that nobody knows. With a `#` in the row only its own `places` may
//! be there, or none.

pub(super) struct Site {
    pub hosts: &'static str,
    pub pages: &'static [&'static str],
}

pub(super) const SITES: &[Site] = &[
    Site {
        // Only the countries where that name is its own: in India it is `google.co.in`.
        hosts: "[www.]google.com|es|de|fr|it|nl|pl|se|be|ie|at|ch|ca|com.mx|com.br|com.ar|com.au|com.tr|co.uk|co.jp|ae|pt|\
                gr|com.vn|co.kr|com.tw|com.hk",
        pages: &[
            // Never `btnI`: it goes to whatever comes first.
            "/search ? q hl gl tbm udm num start",
            "/maps ? q api query",
            // With its words in the query, or in the path.
            "/maps/search ? api query",
            "/maps/search/* ? api query",
            "/maps/place/**",
            "/maps/dir/** ? api origin destination travelmode",
            "/travel/flights ? q hl",
            "/travel/hotels ? q hl",
        ],
    },
    Site {
        hosts: "news.google.com",
        pages: &["/home ? hl gl ceid", "/search ? q hl gl ceid"],
    },
    Site {
        hosts: "translate.google.com",
        pages: &["/ ? sl tl text op hl"],
    },
    Site {
        hosts: "mail.google.com",
        pages: &[
            // Never a mail itself, `#inbox/…`: it counts as read then.
            "/mail # inbox|starred|snoozed|sent|drafts|all|spam|trash search|label/*",
            "/mail/u/N # inbox|starred|snoozed|sent|drafts|all|spam|trash search|label/*",
            // A draft, and never another `view`.
            "/mail ? view=cm fs tf to cc bcc su body #",
            "/mail/u/N ? view=cm fs tf to cc bcc su body #",
        ],
    },
    Site {
        hosts: "calendar.google.com",
        pages: &[
            "/calendar",
            "/calendar/r",
            "/calendar/u/N/r",
            "/calendar/day|week|month|year|agenda",
            "/calendar/r/day|week|month|year|agenda",
            "/calendar/u/N/r/day|week|month|year|agenda",
            "/calendar/day|week|month|year|agenda/N/N/N",
            "/calendar/r/day|week|month|year|agenda/N/N/N",
            "/calendar/u/N/r/day|week|month|year|agenda/N/N/N",
        ],
    },
    Site {
        hosts: "drive.google.com",
        pages: &[
            "/drive",
            "/drive/my-drive|home|recent|starred|shared-with-me",
            "/drive/u/N/my-drive|home|recent|starred|shared-with-me",
            "/drive/search ? q",
        ],
    },
    Site {
        hosts: "docs.google.com",
        pages: &[
            "/document|spreadsheets|presentation",
            "/document|spreadsheets|presentation/u/N",
        ],
    },
    Site {
        hosts: "[www.]youtube.com m.youtube.com",
        pages: &[
            "/results ? search_query sp",
            "/watch ? v t list index",
            "/playlist ? list",
            "/feed/subscriptions|history|trending|you",
            "/@*",
            "/@*/videos",
        ],
    },
    Site {
        hosts: "youtu.be",
        pages: &["/VIDEO ? t"],
    },
    Site {
        hosts: "music.youtube.com",
        pages: &["/search ? q"],
    },
    Site {
        // What is no article has a colon in its name: `Special:UserLogout`.
        hosts: "WIKI.wikipedia.org|wiktionary.org",
        pages: &["/wiki/*", "/w/index.php ? search"],
    },
    Site {
        hosts: "duckduckgo.com",
        pages: &["/ ? q! ia iax kl"],
    },
    Site {
        hosts: "[www.]bing.com",
        pages: &["/search ? q", "/images|news|videos/search ? q"],
    },
    Site {
        hosts: "www.ecosia.org search.brave.com kagi.com",
        pages: &["/search|images|news ? q!"],
    },
    Site {
        hosts: "[www.]amazon.com|es|de|fr|it|nl|pl|se|ie|ca|in|com.mx|com.br|com.au|com.tr|co.uk|co.jp|ae|sa|sg|eg",
        pages: &["/s ? k", "/dp/*", "/*/dp/*"],
    },
    Site {
        hosts: "[www.]ebay.com|es|de|fr|it|nl|pl|be|ie|at|ch|ca|com.au|co.uk|com.hk",
        pages: &["/sch/i.html ? _nkw"],
    },
    Site {
        hosts: "maps.apple.com",
        pages: &[
            "/ ? q query address near ll saddr daddr dirflg",
            "/search|place|directions ? q query address near ll saddr daddr dirflg",
        ],
    },
    Site {
        hosts: "www.openstreetmap.org",
        pages: &["/search ? query"],
    },
    Site {
        hosts: "github.com",
        pages: &[
            "/search ? q type",
            "/notifications|issues|pulls|explore|trending",
            "/OWNER",
            "/OWNER/* ? tab",
            "/OWNER/*/issues|pulls|actions|releases|tags|branches|commits|wiki|discussions|projects|security|pulse|graphs \
             ? q page",
            "/OWNER/*/issues|pull|discussions/N",
            "/OWNER/*/pull/N/files|commits|checks",
            "/OWNER/*/releases/latest",
            "/OWNER/*/releases/tag/*",
            "/OWNER/*/blob|tree|blame/**",
            "/OWNER/*/commit/*",
        ],
    },
    Site {
        hosts: "stackoverflow.com superuser.com serverfault.com *.stackexchange.com",
        pages: &[
            "/search ? q tab",
            "/questions",
            "/questions/N",
            "/questions/N/*",
            "/questions/tagged/*",
        ],
    },
    Site {
        hosts: "[www.]reddit.com old.reddit.com",
        pages: &[
            "/search ? q type sort t",
            "/r/*",
            "/r/*/hot|new|top",
            "/r/*/search ? q",
            "/r/*/comments/*",
            "/r/*/comments/*/TITLE",
        ],
    },
    Site {
        // `/vote`, `/hide` and `/logout` act there by being asked for.
        hosts: "news.ycombinator.com",
        pages: &["/news|newest|front|ask|show|jobs ? p", "/item ? id"],
    },
    Site {
        hosts: "hn.algolia.com",
        pages: &["/ ? q query"],
    },
    Site {
        hosts: "x.com twitter.com",
        pages: &["/home|explore|notifications", "/search ? q f src"],
    },
    Site {
        // Never `/in/…`: the other one sees who looked.
        hosts: "www.linkedin.com",
        pages: &[
            "/feed|jobs|notifications",
            "/search/results/all|people|companies ? keywords",
        ],
    },
    Site {
        hosts: "open.spotify.com",
        pages: &["/search", "/search/*"],
    },
    Site {
        hosts: "www.imdb.com",
        pages: &["/find ? q"],
    },
    Site {
        hosts: "www.deepl.com",
        pages: &["/translator", "/LANGUAGE/translator"],
    },
    Site {
        hosts: "outlook.live.com|office.com|office365.com",
        pages: &[
            "/mail",
            "/mail/0",
            "/mail/inbox",
            "/mail/0/inbox",
            "/calendar",
            "/calendar/view/day|week|month",
            "/mail/deeplink/compose ? to cc bcc subject body",
            "/mail/0/deeplink/compose ? to cc bcc subject body",
        ],
    },
    Site {
        // Never with a query: `?q=` can send.
        hosts: "claude.ai",
        pages: &["/new|recents|projects"],
    },
];

/// Of these only the home page, with `www.` in front or without it.
pub(super) const ONLY_HOME: &[&str] = &[
    // A question in the address is sent at once.
    "chatgpt.com gemini.google.com perplexity.ai copilot.microsoft.com grok.com",
    // What is behind it joins a call.
    "meet.google.com zoom.us teams.microsoft.com teams.live.com webex.com whereby.com meet.jit.si discord.com discord.gg",
    // It writes to somebody, or joins a group.
    "wa.me api.whatsapp.com web.whatsapp.com t.me web.telegram.org m.me signal.me",
    // Nobody sees where it leads.
    "bit.ly t.co goo.gl tinyurl.com lnkd.in ow.ly buff.ly is.gd rebrand.ly cutt.ly shorturl.at tiny.cc rb.gy",
    // It signs in and out.
    "accounts.google.com login.microsoftonline.com appleid.apple.com",
    // Others may see who looked.
    "instagram.com facebook.com tiktok.com",
    // To ask for it starts something.
    "hooks.slack.com hooks.zapier.com maker.ifttt.com webhook.site",
    // It books and pays.
    "paypal.com booking.com airbnb.com",
    // Its pages belong to whoever wrote them, under names that say nothing.
    "gist.github.com",
];

/// Nobody can be called like this on GitHub: these are pages of its own.
pub(super) const OF_GITHUB: &str = "login logout join signup settings new session sessions sponsors orgs organizations \
     apps marketplace codespaces account users notifications issues pulls explore trending search features pricing about \
     contact site security codespace import gist gists copilot watching stars dashboard oauth collections topics events \
     readme enterprise";
