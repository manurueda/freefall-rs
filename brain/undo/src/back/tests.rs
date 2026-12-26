use crate::taken::Thing;
use crate::testing::{Drawing, Listens, World};

#[test]
fn what_a_line_did_goes_back_once() {
    let mut world = World::of_a_mail();
    world.line(1, &[("to", "Ana"), ("subject", "")]);
    assert_eq!(world.take_back(&[1]), ["Field Back [1]"], "the subject did not change");
    assert_eq!(world.drawn.done, ["to: "]);
    assert_eq!(world.drawn.says("to"), "");
    assert!(world.take_back(&[1]).is_empty());
    assert_eq!(world.drawn.done.len(), 1);
}

#[test]
fn five_lines_on_three_things_go_back_from_the_last_to_the_first() {
    let mut world = World::of_a_mail();
    world.line(1, &[("app", "mail")]);
    world.line(2, &[("to", "Ana")]);
    world.line(3, &[("subject", "Trains")]);
    world.line(4, &[("to", "Ana, Theo")]);
    world.line(5, &[("app", "browser")]);
    assert_eq!(
        world.take_back(&[1, 2, 3, 4, 5]),
        ["Field Back [2, 4]", "Field Back [3]", "Front Back [1, 5]"]
    );
    assert_eq!(world.drawn.done, ["to: ", "subject: ", "app: notes"]);
}

/// A line that is refused in the middle goes back at once.
#[test]
fn what_is_under_way_goes_back_too() {
    let mut world = World::of_a_mail();
    world.kept.begins(1, &mut world.drawn);
    world.does(1, "app", "mail");
    assert_eq!(world.take_back(&[1]), ["Front Back [1]"]);
    assert_eq!(world.drawn.done, ["app: notes"]);
}

#[test]
fn what_the_user_wrote_in_a_field_stays() {
    let two_lines = |between: Option<&str>, after: Option<&str>| {
        let mut world = World::of_a_mail();
        world.line(1, &[("to", "Ana")]);
        if let Some(words) = between {
            world.drawn.user("to", words);
        }
        let second = format!("{}, Theo", world.drawn.says("to"));
        world.line(2, &[("to", &second)]);
        if let Some(words) = after {
            world.drawn.user("to", words);
        }
        let taken = world.take_back(&[1, 2]);
        (taken, world.drawn.says("to").to_owned(), world.drawn.done.len())
    };
    let is = |became: &str, holds: &str, puts| (vec![format!("Field {became} [1, 2]")], holds.to_owned(), puts);
    assert_eq!(two_lines(None, None), is("Back", "", 1), "in one move");
    assert_eq!(two_lines(Some("Ana, Bea"), None), is("Yours", "Ana, Bea", 1));
    assert_eq!(two_lines(None, Some("Ana, Bea")), is("Yours", "Ana, Bea", 0));
    // They have done it by hand already.
    assert_eq!(two_lines(None, Some("")), is("Back", "", 0));
}

/// It looks as the first line had left it. The second one saw something else there.
#[test]
fn what_the_user_made_the_same_again_is_theirs() {
    for (writes, done) in [("Ana, Theo", &["to: Ana"][..]), ("Ana", &[])] {
        let mut world = World::of_a_mail();
        world.line(1, &[("to", "Ana")]);
        world.drawn.user("to", "Bea");
        world.line(2, &[("to", "Bea")]);
        world.drawn.user("to", "Ana");
        world.line(3, &[("to", writes)]);
        let taken = world.take_back(&[1, 2, 3]);
        assert!(taken[0].starts_with("Field Yours [1"), "{taken:?}");
        assert_eq!(world.drawn.done, done);
    }
}

/// A page comes up a second later, a list glides on.
#[test]
fn what_comes_late_is_still_the_doing_of_its_line() {
    let mut world = World::of_a_mail();
    world.line(1, &[("app", "notes"), ("tab", "loading")]);
    world.drawn.is("tab", "trains");
    world.kept.settles(&mut world.drawn);
    world.line(2, &[("to", "Ana")]);
    world.drawn.is("app", "browser");
    world.drawn.is("window", "trains");
    world.kept.came_up(&1, "window", &mut world.drawn);
    world.drawn.touches += 1;
    assert_eq!(
        world.take_back(&[1]),
        ["Opened Back [1]", "Front Back [1]", "Front Back [1]"]
    );
    assert_eq!(world.drawn.done, ["window closes", "tab: inbox", "app: notes"]);
    assert_eq!(world.drawn.says("to"), "Ana");
}

#[test]
fn what_comes_after_a_touch_is_theirs() {
    let mut world = World::of_a_mail();
    world.line(1, &[("app", "browser"), ("tab", "inbox")]);
    world.drawn.touches += 1;
    world.drawn.is("tab", "trains");
    world.drawn.is("window", "trains");
    world.kept.came_up(&1, "window", &mut world.drawn);
    // Nobody knows whose window that is, so they may be at work there.
    assert_eq!(world.take_back(&[1]), ["Opened Yours [1]", "Front Yours [1]"]);
    assert!(world.drawn.done.is_empty());
}

#[test]
fn a_window_closes_unless_something_of_the_user_is_in_it() {
    let mut world = World::with_a_window("Dear Ana");
    let back = ["Field Back [2]", "Opened Back [1]", "Front Back [1]"];
    assert_eq!(world.take_back(&[1, 2]), back);
    assert_eq!(world.drawn.done, ["text: ", "window closes", "app: notes"]);

    let mut world = World::with_a_window("Dear Ana");
    world.drawn.user("text", "Dear Ana, hello");
    let yours = ["Field Yours [2]", "Opened Yours [1]", "Front Yours [1]"];
    assert_eq!(world.take_back(&[1, 2]), yours);
    assert!(world.drawn.done.is_empty());

    // Only what came after their words goes back.
    let mut world = World::with_a_window("Dear Ana");
    world.drawn.user("text", "Dear Ana, hello");
    world.line(3, &[("text", "Dear Ana, hello, bye")]);
    let yours = ["Field Yours [2, 3]", "Opened Yours [1]", "Front Yours [1]"];
    assert_eq!(world.take_back(&[1, 2, 3]), yours);
    assert_eq!(world.drawn.done, ["text: Dear Ana, hello"]);

    // The second line came to nothing. It was there all the same, so somebody sees what they wrote.
    let mut world = World::with_a_window("");
    world.drawn.user("text", "Dear Ana");
    assert_eq!(world.take_back(&[1, 2]), ["Opened Yours [1]", "Front Yours [1]"]);
}

#[test]
fn what_a_line_that_stays_has_changed_since_stays() {
    let mut world = World::of_a_mail();
    world.line(1, &[("app", "mail"), ("to", "Ana")]);
    world.line(2, &[("app", "browser"), ("to", "Ana, Theo")]);
    world.drawn.looks.clear();
    // Of a field it is said: the words of the first line are still in it.
    assert_eq!(world.take_back(&[1]), ["Field DidNotWork [1]"]);
    assert!(world.drawn.done.is_empty() && world.drawn.looks.is_empty());
    // It goes back to the right state one day.
    assert_eq!(world.take_back(&[2]), ["Field Back [2]", "Front Back [2]"]);
    assert_eq!(world.drawn.done, ["to: ", "app: notes"]);
}

#[test]
fn a_line_that_stays_between_two_others_is_where_they_end() {
    let mut world = World::of_a_mail();
    world.line(1, &[("app", "mail"), ("to", "Ana")]);
    world.line(2, &[("app", "browser"), ("to", "Ana, Theo")]);
    world.line(3, &[("app", "shop"), ("to", "Ana, Theo, Bea")]);
    let taken = world.take_back(&[1, 3]);
    assert_eq!(taken, ["Field DidNotWork [1, 3]", "Front Back [1, 3]"]);
    assert_eq!(world.drawn.done, ["to: Ana, Theo", "app: browser"]);
    assert_eq!(world.take_back(&[2]), ["Field Back [2]", "Front Back [2]"]);
    assert_eq!(world.drawn.done[2..], ["to: ", "app: notes"]);
}

/// The browser had come to the front for the first page. The second one is in it, too.
#[test]
fn what_a_line_that_stays_needs_as_it_was_stays() {
    let mut world = World::of_a_mail();
    world.line(1, &[("app", "browser")]);
    world.line(2, &[("app", "browser"), ("tab", "trains")]);
    assert!(world.take_back(&[1]).is_empty());
    assert_eq!(world.take_back(&[2]), ["Front Back [2]", "Front Back [2]"]);
    assert_eq!(world.drawn.done, ["tab: inbox", "app: notes"]);
}

/// So it goes mostly: they want the last step back, and then the one before it.
#[test]
fn lines_go_back_one_after_the_other() {
    let mut world = World::of_a_mail();
    world.line(1, &[("app", "mail")]);
    world.line(2, &[("app", "mail"), ("to", "Ana")]);
    assert_eq!(world.take_back(&[2]), ["Field Back [2]"]);
    // Nothing of the second one is left that could hold it.
    assert_eq!(world.take_back(&[1]), ["Front Back [1]"]);
    assert_eq!(world.drawn.done, ["to: ", "app: notes"]);
}

#[test]
fn a_window_stays_open_for_a_line_that_stays_and_was_at_work_in_it() {
    let mut world = World::with_a_window("Dear Ana");
    assert_eq!(world.take_back(&[1]), ["Opened DidNotWork [1]", "Front Back [1]"]);
    assert_eq!(world.drawn.done, ["app: notes"]);
    assert_eq!(world.take_back(&[2]), ["Field Back [2]", "Opened Back [2]"]);
    assert_eq!(world.drawn.done[1..], ["text: ", "window closes"]);
}

/// The app tells of a window only when a later line has been at it already.
#[test]
fn what_came_up_unnoticed_stands_before_what_was_done_to_it() {
    let world = || {
        let mut world = World::of_a_mail();
        world.line(1, &[]);
        world.drawn.is("window", "trains");
        world.kept.begins(2, &mut world.drawn);
        world.does(2, "window", "trains, page 2");
        world.kept.came_up(&1, "window", &mut world.drawn);
        world.kept.ends(&mut world.drawn);
        world
    };
    assert_eq!(world().take_back(&[1, 2]), ["Opened Back [1, 2]"]);
    let mut apart = world();
    assert!(apart.take_back(&[1]).is_empty(), "the second line has it now");
    assert_eq!(apart.take_back(&[2]), ["Opened Back [2]"]);
    assert_eq!(apart.drawn.done, ["window closes"]);
}

#[test]
fn what_nobody_could_see_is_left_alone() {
    // Before the line, as it left it, and now.
    for silent in 0..3 {
        let mut world = World::of_a_mail();
        let busy = |at: usize| (at == silent).then_some("to");
        world.drawn.busy = busy(0);
        world.kept.begins(1, &mut world.drawn);
        world.kept.changes("to", &mut world.drawn);
        world.drawn.is("to", "Ana");
        world.drawn.busy = busy(1);
        world.kept.ends(&mut world.drawn);
        world.drawn.touches += 1;
        world.drawn.busy = busy(2);
        assert_eq!(world.take_back(&[1]), ["Field Unseen [1]"], "{silent}");
        assert!(world.drawn.done.is_empty());
    }
}

/// Nobody has touched the computer, so it is no sign of the user either.
#[test]
fn an_app_that_says_nothing_holds_nothing_else_back() {
    let mut world = World::of_a_mail();
    world.line(1, &[("app", "mail"), ("to", "Ana")]);
    world.drawn.busy = Some("to");
    world.line(2, &[("to", "Ana, Theo")]);
    assert_eq!(world.take_back(&[1, 2]), ["Field Unseen [1, 2]", "Front Back [1]"]);
}

#[test]
fn what_was_in_a_window_is_gone_with_it() {
    let mut world = World::new([
        Drawing::gone("window", Thing::Opened),
        Drawing::gone("text", Thing::Field).within("window").that(Listens::No),
    ]);
    world.line(1, &[("window", "new")]);
    world.drawn.is("text", "");
    world.line(2, &[("text", "Dear Ana")]);
    assert_eq!(world.take_back(&[1, 2]), ["Field Back [2]", "Opened Back [1]"]);
    assert_eq!(world.drawn.done, ["text: ", "window closes"]);

    let mut by_hand = World::with_a_window("Dear Ana");
    by_hand.drawn.touches += 1;
    by_hand.drawn.goes("window");
    by_hand.drawn.is("app", "notes");
    let back = ["Field Back [2]", "Opened Back [1]", "Front Back [1]"];
    assert_eq!(by_hand.take_back(&[1, 2]), back);
    assert!(by_hand.drawn.done.is_empty());
}
