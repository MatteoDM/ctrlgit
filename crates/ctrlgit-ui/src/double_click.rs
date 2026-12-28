//! A double click on one thing. egui counts two clicks by their time and place, whatever is under each: a first
//! one that opened a repository, closed a menu or a view, or moved the rows of a list, made the second a double
//! click on the branch whose row was then there, and checked it out. What acts on a double click asks here.

use std::fmt::Debug;
use std::hash::Hash;

/// The things the last two presses of the left button were on, and when.
type Presses = [Option<(egui::Id, f64)>; 2];

/// Whether this click of the left button on `resp` ends a double click on `what` (`("branch", name)`): both
/// presses on it, the first perhaps on another widget of the same thing (a label, and the list of labels that
/// opens over it). To be asked on every frame, before anything that may not look at it: it takes note of each
/// press.
pub(crate) fn on(resp: &egui::Response, what: impl Hash + Debug) -> bool {
    let clicked = resp.clicked_by(egui::PointerButton::Primary);
    let (now, presses_now, releases) = resp.ctx.input(|input| {
        let count = |down: bool| {
            let of_the_left = |event: &&egui::Event| {
                matches!(
                    event,
                    egui::Event::PointerButton {
                        button: egui::PointerButton::Primary,
                        pressed,
                        ..
                    } if *pressed == down
                )
            };
            input.events.iter().filter(of_the_left).count()
        };
        (input.time, count(true), count(false))
    });
    let pressed = presses_now > 0 && (clicked || resp.is_pointer_button_down_on());
    if !clicked && !pressed {
        return false;
    }
    // Both in one slow frame: nothing moved in between.
    let in_one_frame = releases > 1 && resp.double_clicked();
    let what = egui::Id::unique(("double click on", what));
    let noted = egui::Id::unique("the last things pressed");
    let within = resp
        .ctx
        .options(|options| options.input_options.max_double_click_delay);
    resp.ctx.data_mut(|data| {
        let mut presses: Presses = data.get_temp(noted).unwrap_or_default();
        if pressed {
            // Both, when one slow frame has two.
            for _ in 0..presses_now {
                presses = [presses[1], Some((what, now))];
            }
        }
        let on_it = |press: Option<(egui::Id, f64)>| press.filter(|(id, _)| *id == what);
        let twice = clicked
            && match (on_it(presses[0]), on_it(presses[1])) {
                (Some((_, first)), Some((_, second))) => second - first < within || in_one_frame,
                _ => in_one_frame,
            };
        // A third click begins again.
        data.insert_temp(noted, if twice { Presses::default() } else { presses });
        twice
    })
}
