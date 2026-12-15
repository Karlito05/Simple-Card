//! The user's cards and the order the list shows them in.
//!
//! The cards are kept in their custom order, the order the user arranged by
//! dragging. The list shows the pinned cards first, always in that custom
//! order, then the other cards sorted by the chosen `SortMode`.

use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use slint::{Color, SharedString, VecModel};

use crate::persistence::CardRecord;
use crate::{Card, CodeFormat, SortMode};

pub struct Library {
    /// All cards, in custom order.
    records: Vec<CardRecord>,
    sort: SortMode,
    /// For each row of the list, the index of its card in `records`.
    order: Vec<usize>,
    model: Rc<VecModel<Card>>,
}

impl Library {
    pub fn new(records: Vec<CardRecord>, sort: SortMode) -> Self {
        let mut library = Self {
            records,
            sort,
            order: Vec::new(),
            model: Rc::new(VecModel::default()),
        };
        library.refresh();
        library
    }

    /// The model the UI shows, in list order.
    pub fn model(&self) -> Rc<VecModel<Card>> {
        self.model.clone()
    }

    pub fn records(&self) -> &[CardRecord] {
        &self.records
    }

    /// How many cards are pinned; they are the first rows of the list.
    pub fn pinned_count(&self) -> usize {
        self.records.iter().filter(|card| card.pinned).count()
    }

    pub fn set_sort(&mut self, sort: SortMode) {
        self.sort = sort;
        self.refresh();
    }

    /// Adds a card at the end of the custom order; returns its row.
    pub fn add(&mut self, name: &str, color: Color, code: &str, format: CodeFormat) -> usize {
        self.records.push(CardRecord {
            name: name.to_owned(),
            color,
            code: code.to_owned(),
            format,
            pinned: false,
            uses: 0,
            // A new card counts as just used, so it shows up first when sorting by recency.
            last_used: now(),
        });
        self.refresh();
        self.row_of(self.records.len() - 1)
    }

    /// Replaces the contents of the card in `row`; returns its new row.
    pub fn edit(
        &mut self,
        row: usize,
        name: &str,
        color: Color,
        code: &str,
        format: CodeFormat,
    ) -> Option<usize> {
        let index = *self.order.get(row)?;
        let card = &mut self.records[index];
        card.name = name.to_owned();
        card.color = color;
        card.code = code.to_owned();
        card.format = format;
        self.refresh();
        Some(self.row_of(index))
    }

    pub fn delete(&mut self, row: usize) -> Option<()> {
        let index = *self.order.get(row)?;
        self.records.remove(index);
        self.refresh();
        Some(())
    }

    /// Counts a use of the card in `row`; returns its new row.
    pub fn record_use(&mut self, row: usize) -> Option<usize> {
        let index = *self.order.get(row)?;
        let card = &mut self.records[index];
        card.uses = card.uses.saturating_add(1);
        card.last_used = now();
        self.refresh();
        Some(self.row_of(index))
    }

    /// Pins or unpins the card in `row`; returns its new row.
    pub fn toggle_pin(&mut self, row: usize) -> Option<usize> {
        let index = *self.order.get(row)?;
        let card = self.records.remove(index);
        let pinned = !card.pinned;
        // A newly pinned card goes below the cards pinned before it; an
        // unpinned one goes to the top of the unpinned cards, so it stays
        // where the user saw it when the list is in custom order.
        let position = if pinned {
            self.last_pinned_position().map_or(0, |position| position + 1)
        } else {
            self.records
                .iter()
                .position(|other| !other.pinned)
                .unwrap_or(self.records.len())
        };
        self.records.insert(position, CardRecord { pinned, ..card });
        self.refresh();
        Some(self.row_of(position))
    }

    /// Moves the card in row `from` to row `to`, within its group: the pinned
    /// cards, or the others when the list is in custom order. Returns whether
    /// the card moved.
    pub fn move_card(&mut self, from: usize, to: usize) -> bool {
        let pinned_count = self.pinned_count();
        let group = if from < pinned_count {
            0..pinned_count
        } else if self.sort == SortMode::Custom {
            pinned_count..self.order.len()
        } else {
            return false;
        };
        if from == to || !group.contains(&from) || !group.contains(&to) {
            return false;
        }

        let mut rows: Vec<usize> = self.order[group.clone()].to_vec();
        let moved = rows.remove(from - group.start);
        rows.insert(to - group.start, moved);

        // The group's cards keep the places they have in `records`, but fill
        // them in their new list order; the other cards don't move.
        let mut places = rows.clone();
        places.sort_unstable();
        let cards: Vec<CardRecord> = rows.iter().map(|&index| self.records[index].clone()).collect();
        for (place, card) in places.into_iter().zip(cards) {
            self.records[place] = card;
        }
        self.refresh();
        true
    }

    fn last_pinned_position(&self) -> Option<usize> {
        self.records.iter().rposition(|card| card.pinned)
    }

    fn row_of(&self, index: usize) -> usize {
        self.order.iter().position(|&other| other == index).unwrap_or(0)
    }

    /// Recomputes the list order and updates the model.
    fn refresh(&mut self) {
        self.order = list_order(&self.records, self.sort);
        let cards = self.order.iter().map(|&index| to_card(&self.records[index]));
        self.model.set_vec(cards.collect::<Vec<_>>());
    }
}

/// The indices of `records` in the order the list shows them.
fn list_order(records: &[CardRecord], sort: SortMode) -> Vec<usize> {
    let (mut order, mut others): (Vec<usize>, Vec<usize>) =
        (0..records.len()).partition(|&index| records[index].pinned);

    // Stable sorts: equal cards keep their custom order.
    match sort {
        SortMode::Recent => {
            others.sort_by_key(|&index| std::cmp::Reverse(records[index].last_used));
        }
        SortMode::Usage => others.sort_by_key(|&index| {
            let card = &records[index];
            std::cmp::Reverse((card.uses, card.last_used))
        }),
        SortMode::Name => others.sort_by_cached_key(|&index| records[index].name.to_lowercase()),
        _ => {}
    }
    order.extend(others);
    order
}

fn to_card(record: &CardRecord) -> Card {
    Card {
        name: SharedString::from(record.name.as_str()),
        color: record.color,
        code: SharedString::from(record.code.as_str()),
        format: record.format,
        pinned: record.pinned,
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

#[cfg(test)]
mod tests {
    use slint::Model;

    use super::*;

    fn record(name: &str, pinned: bool, uses: u32, last_used: u64) -> CardRecord {
        CardRecord {
            name: name.to_owned(),
            color: Color::from_rgb_u8(0, 0, 0),
            code: "1".to_owned(),
            format: CodeFormat::Code128,
            pinned,
            uses,
            last_used,
        }
    }

    fn names(library: &Library) -> Vec<String> {
        library.model().iter().map(|card| card.name.to_string()).collect()
    }

    fn sample(sort: SortMode) -> Library {
        Library::new(
            vec![
                record("Bakery", false, 5, 10),
                record("Cinema", true, 0, 0),
                record("apothecary", false, 1, 30),
                record("Deli", false, 5, 20),
                record("Eyewear", true, 9, 40),
            ],
            sort,
        )
    }

    #[test]
    fn pinned_cards_come_first_in_custom_order() {
        for sort in [SortMode::Recent, SortMode::Usage, SortMode::Name, SortMode::Custom] {
            let names = names(&sample(sort));
            assert_eq!(names[..2], ["Cinema", "Eyewear"], "{sort:?}");
        }
    }

    #[test]
    fn sorts_the_other_cards() {
        assert_eq!(names(&sample(SortMode::Recent))[2..], ["apothecary", "Deli", "Bakery"]);
        assert_eq!(names(&sample(SortMode::Usage))[2..], ["Deli", "Bakery", "apothecary"]);
        assert_eq!(names(&sample(SortMode::Name))[2..], ["apothecary", "Bakery", "Deli"]);
        assert_eq!(names(&sample(SortMode::Custom))[2..], ["Bakery", "apothecary", "Deli"]);
    }

    #[test]
    fn using_a_card_moves_it_up() {
        let mut library = sample(SortMode::Recent);
        let row = library.record_use(4).unwrap();
        assert_eq!(row, 2);
        assert_eq!(names(&library)[2], "Bakery");
        assert_eq!(library.records()[0].uses, 6);
    }

    #[test]
    fn moves_cards_within_their_group() {
        let mut library = sample(SortMode::Custom);
        assert!(library.move_card(0, 1));
        assert_eq!(names(&library), ["Eyewear", "Cinema", "Bakery", "apothecary", "Deli"]);

        assert!(library.move_card(4, 2));
        assert_eq!(names(&library), ["Eyewear", "Cinema", "Deli", "Bakery", "apothecary"]);

        // Not across groups.
        assert!(!library.move_card(2, 0));

        // The other cards are only arranged by hand in custom order.
        library.set_sort(SortMode::Name);
        assert!(!library.move_card(2, 3));
        assert!(library.move_card(1, 0));
        assert_eq!(names(&library)[..2], ["Cinema", "Eyewear"]);
    }

    #[test]
    fn pinning_adds_the_card_to_the_end_of_the_pinned_cards() {
        let mut library = sample(SortMode::Custom);
        let row = library.toggle_pin(3).unwrap();
        assert_eq!(row, 2);
        assert_eq!(names(&library), ["Cinema", "Eyewear", "apothecary", "Bakery", "Deli"]);
        assert_eq!(library.pinned_count(), 3);

        let row = library.toggle_pin(0).unwrap();
        assert_eq!(row, 2);
        assert_eq!(names(&library), ["Eyewear", "apothecary", "Cinema", "Bakery", "Deli"]);
    }

    #[test]
    fn adds_edits_and_deletes() {
        let mut library = sample(SortMode::Recent);
        let row = library.add("Florist", Color::default(), "2", CodeFormat::Qr);
        assert_eq!(row, 2);

        let row = library
            .edit(row, "Garden", Color::default(), "3", CodeFormat::Qr)
            .unwrap();
        assert_eq!(names(&library)[row], "Garden");

        library.delete(row).unwrap();
        assert_eq!(library.model().row_count(), 5);
        assert!(library.delete(9).is_none());
    }
}
