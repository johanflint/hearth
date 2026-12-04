use std::cmp::Ordering;
use std::iter::Peekable;
use std::str::Chars;

/// Compares names the way people read them: ignoring case, and runs of digits by their value, so
/// "Lamp 2" comes before "Lamp 10" and "bureau" before "Zolder".
pub(super) fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut a = a.chars().peekable();
    let mut b = b.chars().peekable();
    loop {
        let ordering = match (a.peek(), b.peek()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                compare_numbers(&take_number(&mut a), &take_number(&mut b))
            }
            (Some(_), Some(_)) => {
                let (x, y) = (a.next().unwrap(), b.next().unwrap());
                x.to_lowercase().cmp(y.to_lowercase())
            }
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
}

fn take_number(chars: &mut Peekable<Chars>) -> String {
    let mut digits = String::new();
    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
        digits.push(digit);
    }
    digits
}

/// Compares as text instead of parsing, so numbers of any length work
fn compare_numbers(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::numbers_by_value("Lamp 2", "Lamp 10")]
    #[case::ignores_case("bureau", "Zolder")]
    #[case::ignores_case_beyond_ascii("étage", "Étude")]
    #[case::prefix_first("Lamp", "Lamp 1")]
    #[case::number_after_a_shared_number("v1.9", "v1.10")]
    #[case::leading_zeros_by_value("Lamp 007", "Lamp 10")]
    #[case::numbers_longer_than_u64("Lamp 99999999999999999999", "Lamp 100000000000000000000")]
    #[case::digits_before_letters("1st floor", "Attic")]
    fn orders_naturally(#[case] first: &str, #[case] second: &str) {
        assert_eq!(natural_cmp(first, second), Ordering::Less);
        assert_eq!(natural_cmp(second, first), Ordering::Greater);
    }

    #[rstest]
    #[case::identical("Lamp 2", "Lamp 2")]
    #[case::different_case("LAMP", "lamp")]
    #[case::leading_zeros("Lamp 02", "Lamp 2")]
    #[case::empty("", "")]
    fn treats_as_equal(#[case] a: &str, #[case] b: &str) {
        assert_eq!(natural_cmp(a, b), Ordering::Equal);
    }
}
