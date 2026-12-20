use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnippetRef {
    Id(i64),
    Alias(String),
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RefParseError {
    #[error("invalid reference '{0}'")]
    Invalid(String),
}

pub fn parse_ref(input: &str) -> Result<SnippetRef, RefParseError> {
    if input.is_empty() {
        return Err(RefParseError::Invalid(input.to_owned()));
    }
    if let Ok(id) = input.parse::<i64>() {
        if id > 0 {
            return Ok(SnippetRef::Id(id));
        }
    }
    if input.starts_with(|c: char| c.is_ascii_digit())
        || (input.starts_with('-') && input[1..].chars().all(|c| c.is_ascii_digit()))
    {
        return Err(RefParseError::Invalid(input.to_owned()));
    }
    Ok(SnippetRef::Alias(input.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_id_and_alias() {
        assert_eq!(parse_ref("42"), Ok(SnippetRef::Id(42)));
        assert_eq!(
            parse_ref("docker-clean"),
            Ok(SnippetRef::Alias("docker-clean".into()))
        );
    }

    #[test]
    fn rejects_empty_and_numeric_invalid() {
        assert!(parse_ref("").is_err());
        assert!(parse_ref("-1").is_err());
        assert!(parse_ref("12x").is_err());
    }
}
