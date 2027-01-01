// PixelR, https://github.com/Rover1218/PixelR
// Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
// Изменено в CorpaIs: см. README.md рядом.

//! New names for many files at once (pure). What is typed is the pattern:
//! `#` counts (`###` with zeros in front), `*` is the old name, and
//! `old > new` puts one text in place of another. The ending always stays.

use std::collections::HashSet;

use super::ops::bad_name;

/// The new names for `names`, in the same order. `taken` are the other names
/// in the folder. An error says in words what is wrong.
pub fn renamed(names: &[String], pattern: &str, taken: &HashSet<String>) -> Result<Vec<String>, String> {
    if pattern.trim().is_empty() {
        return Err(crate::i18n::tr("Введите имя: # — номер, * — старое имя", "Enter a name: # is the number, * is the original name").into());
    }
    let swap = pattern.split_once(" > ").or_else(|| pattern.strip_suffix(" >").map(|old| (old, "")));
    let digits = pattern.chars().skip_while(|c| *c != '#').take_while(|c| *c == '#').count();
    let signs = "#".repeat(digits);
    let new = |i: usize, name: &String| {
        let (stem, end) = name.rfind('.').filter(|at| *at > 0).map_or((name.as_str(), ""), |at| name.split_at(at));
        let stem = match swap {
            Some((old, new)) if !old.is_empty() => stem.replace(old, new),
            Some(_) => return Err(crate::i18n::tr("Перед стрелкой напишите, что заменить", "Enter the text to replace before the arrow").to_string()),
            None => {
                let counted = if digits > 0 { pattern.replacen(&signs, &format!("{:0digits$}", i + 1), 1) } else { pattern.to_string() };
                counted.replace('*', stem)
            }
        };
        let name = format!("{stem}{end}");
        match bad_name(&stem).or_else(|| bad_name(&name)) {
            Some(why) => Err(why.to_string()),
            None => Ok(name),
        }
    };
    let all: Vec<String> = names.iter().enumerate().map(|(i, n)| new(i, n)).collect::<Result<_, _>>()?;
    let mut seen: HashSet<String> = taken.iter().map(|t| t.to_lowercase()).collect();
    match all.iter().find(|n| !seen.insert(n.to_lowercase())) {
        Some(twice) => Err(crate::trf!("Имя «{twice}» получилось бы не у одного файла. Добавьте #, чтобы их пронумеровать", "Multiple files would get the name “{twice}”. Add # to number them")),
        None => Ok(all),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    fn to(old: &[&str], pattern: &str) -> Vec<String> {
        renamed(&names(old), pattern, &HashSet::new()).unwrap()
    }

    #[test]
    fn a_number_sign_counts_and_the_ending_stays() {
        assert_eq!(to(&["b.JPG", "a.png", "c"], "Trip #"), ["Trip 1.JPG", "Trip 2.png", "Trip 3"]);
        assert_eq!(to(&["a.jpg", "b.jpg"], "###"), ["001.jpg", "002.jpg"]);
        assert_eq!(to(&["archive.tar.gz"], "x#"), ["x1.gz"]);
    }

    #[test]
    fn a_star_is_the_old_name() {
        assert_eq!(to(&["one.txt", "two.txt"], "2026 * (#)"), ["2026 one (1).txt", "2026 two (2).txt"]);
    }

    #[test]
    fn one_text_takes_the_place_of_another() {
        assert_eq!(to(&["IMG_1.jpg", "IMG_2.jpg", "other.jpg"], "IMG_ > Trip "), ["Trip 1.jpg", "Trip 2.jpg", "other.jpg"]);
        assert_eq!(to(&["a copy.txt"], " copy > "), ["a.txt"], "with nothing: taken away");
    }

    #[test]
    fn two_files_never_get_the_same_name() {
        assert!(renamed(&names(&["a.txt", "b.txt"]), "same", &HashSet::new()).unwrap_err().contains("same.txt"));
        assert!(renamed(&names(&["a.txt"]), "B", &["b.TXT".to_lowercase()].into()).is_err(), "there is one already, whatever its capitals");
        assert!(renamed(&names(&["a.txt", "b.txt"]), "* > x", &HashSet::new()).is_ok(), "a star before the arrow is only a sign that isn't there");
        // They may take each other's names.
        assert_eq!(to(&["2.txt", "1.txt"], "#"), ["1.txt", "2.txt"]);
    }

    #[test]
    fn what_windows_cant_have_is_refused() {
        for bad in ["", "  ", "a/b", "a:#", " > "] {
            assert!(renamed(&names(&["a.txt"]), bad, &HashSet::new()).is_err(), "{bad:?}");
        }
        assert!(renamed(&names(&["a"]), "a > ", &HashSet::new()).is_err(), "nothing would be left");
    }
}
