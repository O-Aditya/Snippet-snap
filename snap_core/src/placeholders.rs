use std::collections::{HashMap, HashSet};

pub fn find_variables(content: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut seen = HashSet::new();
    let bytes = content.as_bytes();
    let mut i = 0;
    while i + 4 <= bytes.len() {
        if &bytes[i..i + 2] != b"{{" {
            i += 1;
            continue;
        }
        if let Some(end) = content[i + 2..].find("}}") {
            let name = &content[i + 2..i + 2 + end];
            if valid_name(name) && seen.insert(name.to_owned()) {
                names.push(name.to_owned());
            }
            i = i + 2 + end + 2;
        } else {
            break;
        }
    }
    names
}

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

pub fn replace_variables(content: &str, values: &HashMap<String, String>) -> String {
    let mut result = content.to_owned();
    for (name, value) in values {
        result = result.replace(&format!("{{{{{name}}}}}"), value);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_deduplicated_names_in_order() {
        let names = find_variables("{{HOST}} {{PORT}}/{{HOST}} {{BAD-name}}");
        assert_eq!(names, vec!["HOST", "PORT"]);
    }

    #[test]
    fn replaces_all_occurrences() {
        let mut values = HashMap::new();
        values.insert("HOST".into(), "example.com".into());
        assert_eq!(
            replace_variables("ssh {{HOST}} {{HOST}}", &values),
            "ssh example.com example.com"
        );
    }
}
