//! "Sync N entries to <provider>?" question with a Details view.

use iced::Element;
use iced::widget::Widget as _;
use iced::widget::{checkbox, column, text};
use tt_core::worker::CatchUpOffer;

use super::style::{STYLE, dialog_button, dialog_buttons};
use crate::app::Message;

pub fn question(offer: &CatchUpOffer) -> String {
    let entries = super::style::plural(offer.plan.total(), "entry", "entries");
    format!("Sync {entries} to {}?", offer.provider)
}

pub fn dialog(
    offer: &CatchUpOffer,
    details: bool,
    include_unmatched: bool,
    time: super::TimeFormat,
) -> Element<'_, Message> {
    let size = STYLE.text_size;
    let small = STYLE.small_text_size;
    let mut col = column![text(question(offer)).size(size)].spacing(STYLE.spacing);
    if details {
        let plan = &offer.plan;
        col = col.push(
            text(format!(
                "New: {} · Updated: {} · Deleted: {}",
                plan.new.len(),
                plan.outdated.len(),
                plan.pending_delete.len()
            ))
            .size(small)
            .boxed(),
        );
        if !plan.unmatched.is_empty() {
            col = col.push(
                text(format!(
                    "{} new entries use names {} does not have:",
                    plan.unmatched.len(),
                    offer.provider
                ))
                .size(small)
                .boxed(),
            );
            for u in plan.unmatched.iter().take(20) {
                col = col.push(
                    text(format!(
                        "{} — {}",
                        time.date_time(u.start),
                        u.names.join(", ")
                    ))
                    .size(small)
                    .boxed(),
                );
            }
            if plan.unmatched.len() > 20 {
                col = col.push(
                    text(format!("… and {} more", plan.unmatched.len() - 20))
                        .size(small)
                        .boxed(),
                );
            }
            col = col.push(
                checkbox(include_unmatched)
                    .label("Include entries with unmatched names (sent without those fields)")
                    .on_toggle(Message::IncludeUnmatched)
                    .text_size(small)
                    .boxed(),
            );
        }
    }
    let buttons = [
        Some(dialog_button("Not now", Some(Message::DismissCatchUp))),
        (!details).then(|| dialog_button("Details", Some(Message::CatchUpDetails))),
        Some(dialog_button("Sync", Some(Message::CatchUp))),
    ];
    super::style::dialog(col.push(dialog_buttons(buttons.into_iter().flatten()))).boxed()
}

#[cfg(test)]
mod tests {
    use tt_core::model::{AccountId, EntryId};
    use tt_core::sync::catchup::{CatchUpPlan, Unmatched};

    use super::*;

    fn offer() -> CatchUpOffer {
        CatchUpOffer {
            provider: "Jibble".into(),
            plan: CatchUpPlan {
                account: AccountId::new(),
                new: (0..3).map(|_| EntryId::new()).collect(),
                outdated: vec![EntryId::new(), EntryId::new()],
                pending_delete: vec![EntryId::new()],
                unmatched: vec![Unmatched {
                    entry: EntryId::new(),
                    start: jiff::Timestamp::now(),
                    names: vec!["Project \"X\"".into()],
                }],
            },
        }
    }

    #[test]
    fn question_counts_everything() {
        assert_eq!(question(&offer()), "Sync 6 entries to Jibble?");
    }

    #[test]
    fn details_show_counts_and_unmatched() {
        let offer = offer();
        let mut ui = iced_test::simulator(dialog(
            &offer,
            false,
            true,
            super::super::TimeFormat::default(),
        ));
        ui.click("Details").unwrap();
        assert!(matches!(
            ui.into_messages().collect::<Vec<_>>().as_slice(),
            [Message::CatchUpDetails]
        ));
        let mut ui = iced_test::simulator(dialog(
            &offer,
            true,
            true,
            super::super::TimeFormat::default(),
        ));
        assert!(ui.find("New: 3 · Updated: 2 · Deleted: 1").is_ok());
        ui.click("Sync").unwrap();
        assert!(matches!(
            ui.into_messages().collect::<Vec<_>>().as_slice(),
            [Message::CatchUp]
        ));
    }
}
