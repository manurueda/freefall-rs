use crate::taken::Thing;
use crate::testing::{Drawing, Listens, World};

#[test]
fn closing_a_tab_shows_the_one_beside_it() {
    let world = |beside| {
        World::new([
            Drawing::gone("new tab", Thing::Opened).moving("tab", beside),
            Drawing::new("tab", Thing::Front, "inbox").last(0),
        ])
    };
    for (beside, done) in [
        ("news", &["new tab closes", "tab: inbox"][..]),
        ("inbox", &["new tab closes"]),
    ] {
        let mut world = world(beside);
        world.line(1, &[("new tab", "trains"), ("tab", "trains")]);
        assert_eq!(world.take_back(&[1]), ["Opened Back [1]", "Front Back [1]"]);
        assert_eq!(world.drawn.done, done);
    }
    // It was right already, as they had gone there by hand.
    let mut world = world("news");
    world.line(1, &[("new tab", "trains"), ("tab", "trains")]);
    world.drawn.user("tab", "inbox");
    assert_eq!(world.take_back(&[1]), ["Opened Back [1]", "Front Back [1]"]);
    assert_eq!(world.drawn.done, ["new tab closes", "tab: inbox"]);
}

#[test]
fn what_a_later_one_has_moved_is_put_once_more() {
    let world = |of_the_tab: Option<&'static str>| {
        let tab = Drawing::new("tab", Thing::Front, "inbox").last(0);
        let mut world = World::new([
            Drawing::new("app", Thing::Front, "notes").last(1).moving("tab", "news"),
            match of_the_tab {
                Some(app) => tab.moving("app", app),
                None => tab,
            },
        ]);
        world.line(1, &[("tab", "trains"), ("app", "browser")]);
        world
    };
    let mut once = world(None);
    assert_eq!(once.take_back(&[1]), ["Front Back [1]", "Front Back [1]"]);
    assert_eq!(once.drawn.done, ["tab: inbox", "app: notes", "tab: inbox"]);
    // Two that move each other come to an end, and what is said of them is true.
    let mut ever = world(Some("browser"));
    assert_eq!(ever.take_back(&[1]), ["Front DidNotWork [1]", "Front Back [1]"]);
    let done = ["tab: inbox", "app: notes", "tab: inbox", "app: notes"];
    assert_eq!(ever.drawn.done, done);
}

#[test]
fn after_a_stop_it_goes_on_where_it_was() {
    // Whoever stops it by hand has touched the computer.
    for touches in [0, 1] {
        let mut world = World::of_a_mail();
        world.line(1, &[("app", "mail")]);
        world.line(2, &[("to", "Ana")]);
        world.line(3, &[("subject", "Trains")]);
        world.drawn.stops_after = 1;
        let stopped = ["Field Back [3]", "Field Stopped [2]", "Front Stopped [1]"];
        assert_eq!(world.take_back(&[1, 2, 3]), stopped);
        assert_eq!(world.drawn.done, ["subject: "]);
        world.drawn.touches += touches;
        world.drawn.stops_after = usize::MAX;
        assert_eq!(world.take_back(&[1, 2, 3]), ["Field Back [2]", "Front Back [1]"]);
        assert_eq!(world.drawn.done[1..], ["to: ", "app: notes"]);
        assert!(world.take_back(&[1, 2, 3]).is_empty());
    }
}

/// Until it closes they can write in a window, also where all was back already.
#[test]
fn after_a_stop_somebody_sees_what_they_have_written() {
    let mut world = World::with_a_window("Dear Ana");
    world.drawn.stops_after = 1;
    let stopped = ["Field Back [2]", "Opened Stopped [1]", "Front Stopped [1]"];
    assert_eq!(world.take_back(&[1, 2]), stopped);
    world.drawn.user("text", "Dear Theo");
    world.drawn.stops_after = usize::MAX;
    let yours = ["Field Yours [2]", "Opened Yours [1]", "Front Yours [1]"];
    assert_eq!(world.take_back(&[1, 2]), yours);
    assert_eq!(world.drawn.done, ["text: "]);
}

#[test]
fn what_could_not_go_back_says_why() {
    let written = |listens| {
        let mut world = World::new([Drawing::new("to", Thing::Field, "").that(listens)]);
        world.line(1, &[("to", "Ana")]);
        world
    };
    for (listens, why) in [
        (Listens::Asks, "AppAsks"),
        (Listens::No, "DidNotWork"),
        (Listens::Unseen, "Unseen"),
        (Listens::Hushes, "Unseen"),
    ] {
        let mut world = written(listens);
        assert_eq!(world.take_back(&[1]), [format!("Field {why} [1]")]);
        assert_eq!(world.drawn.done, ["to: "], "once");
        assert!(world.take_back(&[1]).is_empty(), "it is through");
    }
    let mut gone = written(Listens::Yes);
    gone.drawn.goes("to");
    assert_eq!(gone.take_back(&[1]), ["Field IsGone [1]"]);
    assert!(gone.drawn.done.is_empty());
}

#[test]
fn what_the_user_does_meanwhile_is_not_overwritten() {
    let mut world = World::of_a_mail();
    world.line(1, &[("subject", "Trains")]);
    world.line(2, &[("to", "Ana")]);
    world.drawn.meanwhile = Some((1, "subject", "Boats".into()));
    assert_eq!(world.take_back(&[1, 2]), ["Field Back [2]", "Field Stopped [1]"]);
    assert_eq!(world.take_back(&[1]), ["Field Yours [1]"]);
    assert_eq!(world.drawn.says("subject"), "Boats");

    // No line was in that field, so nobody sees that they write there.
    let mut world = World::of_a_mail();
    world.line(1, &[("app", "mail"), ("window", "new"), ("to", "Ana")]);
    world.drawn.is("text", "");
    world.drawn.meanwhile = Some((1, "text", "Dear Theo".into()));
    let stopped = ["Field Back [1]", "Opened Stopped [1]", "Front Stopped [1]"];
    assert_eq!(world.take_back(&[1]), stopped);
    assert_eq!(world.drawn.says("text"), "Dear Theo");
}
