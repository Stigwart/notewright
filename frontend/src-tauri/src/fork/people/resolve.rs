//! FORK: RD-3 - which person an owner's name in a summary means. Fixed
//! rules, no model, and it never guesses between two people.

use super::store::Person;

fn clean(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn first_word(name: &str) -> &str {
    name.split(' ').next().unwrap_or("")
}

/// The one person in `people` the name fits, if exactly one does: by full
/// name, else by first name (when either side gives only a first name).
fn only<'a>(owner: &str, people: &[&'a Person]) -> Option<&'a Person> {
    let named = |p: &&'a Person| p.name.as_deref().map(clean).filter(|n| !n.is_empty());
    let full: Vec<&'a Person> = people
        .iter()
        .filter(|p| named(p).is_some_and(|n| n == owner))
        .copied()
        .collect();
    match full.len() {
        1 => return Some(full[0]),
        0 => {}
        _ => return None,
    }
    let first: Vec<&'a Person> = people
        .iter()
        .filter(|p| {
            named(p).is_some_and(|n| {
                let one_is_short = !n.contains(' ') || !owner.contains(' ');
                one_is_short && first_word(&n) == first_word(owner)
            })
        })
        .copied()
        .collect();
    (first.len() == 1).then(|| first[0])
}

/// The person `owner` means: one of the meeting's `attendees` if exactly
/// one fits, else the one person among `everyone` who fits; otherwise
/// `None`, and the name stays text.
pub fn resolve<'a>(
    owner: &str,
    attendees: &[&'a Person],
    everyone: &'a [Person],
) -> Option<&'a Person> {
    let owner = clean(owner);
    if owner.is_empty() {
        return None;
    }
    if let Some(person) = only(&owner, attendees) {
        return Some(person);
    }
    // Two attendees fit: do not look further and pick a third.
    let fits = |p: &Person| {
        p.name
            .as_deref()
            .map(clean)
            .is_some_and(|n| n == owner || first_word(&n) == first_word(&owner))
    };
    if attendees.iter().filter(|p| fits(p)).count() > 1 {
        return None;
    }
    let all: Vec<&Person> = everyone.iter().collect();
    only(&owner, &all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: &str, name: &str) -> Person {
        Person {
            id: id.into(),
            key: format!("{}@example.com", id),
            name: Some(name.into()),
            email: Some(format!("{}@example.com", id)),
        }
    }

    #[test]
    fn an_attendee_is_found_by_full_name_then_by_first_name() {
        let everyone = vec![
            person("ed", "Ed Brooks"),
            person("ed2", "Ed Stone"),
            person("ana", "Ana Ruiz"),
        ];
        let at_meeting = vec![&everyone[0], &everyone[2]];
        let id = |owner: &str, attendees: &[&Person]| {
            resolve(owner, attendees, &everyone).map(|p| p.id.clone())
        };
        assert_eq!(id("ed brooks", &at_meeting).as_deref(), Some("ed"));
        assert_eq!(id("  Ed ", &at_meeting).as_deref(), Some("ed"));
        assert_eq!(id("Ana", &at_meeting).as_deref(), Some("ana"));
        // Not at the meeting: found across People only if one person fits.
        assert_eq!(id("Ana", &[]).as_deref(), Some("ana"));
        assert_eq!(id("Ed", &[]), None, "two Eds: never guessed");
        assert_eq!(id("Ed Stone", &[]).as_deref(), Some("ed2"));
        assert_eq!(id("Priya", &at_meeting), None);
        assert_eq!(id("", &at_meeting), None);
    }

    #[test]
    fn two_attendees_who_fit_are_never_chosen_between() {
        let everyone = vec![person("ed", "Ed Brooks"), person("ed2", "Ed Stone")];
        let both = vec![&everyone[0], &everyone[1]];
        assert!(resolve("Ed", &both, &everyone).is_none());
        assert_eq!(
            resolve("Ed Stone", &both, &everyone).map(|p| p.id.as_str()),
            Some("ed2")
        );
        // A different full name does not match on its first word alone.
        assert!(resolve("Ed Miller", &both, &everyone).is_none());
    }

    #[test]
    fn a_person_without_a_name_is_never_matched() {
        let mut nameless = person("x", "");
        nameless.name = None;
        let everyone = vec![nameless];
        assert!(resolve("x", &[], &everyone).is_none());
    }
}
