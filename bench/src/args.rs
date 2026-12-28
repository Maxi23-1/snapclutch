//! The command line: names that start with `--`, each with or without a value.

use std::str::FromStr;

pub struct Args(Vec<String>);

impl Args {
    pub fn new(arguments: impl IntoIterator<Item = String>) -> Self {
        Self(arguments.into_iter().collect())
    }

    pub fn has(&self, name: &str) -> bool {
        self.0.iter().any(|argument| argument == name)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        let at = self.0.iter().position(|argument| argument == name)?;
        self.0.get(at + 1).map(String::as_str)
    }

    /// The value, or `usual` if it was not given. A value that makes no sense ends the program, because a
    /// measurement with other settings than the wanted ones is worse than none.
    pub fn number<T: FromStr>(&self, name: &str, usual: T) -> T {
        match self.get(name) {
            None => usual,
            Some(text) => text.parse().unwrap_or_else(|_| {
                eprintln!("{name} {text} is not a number that fits");
                std::process::exit(2);
            }),
        }
    }

    /// The first argument, if it is not a name.
    pub fn first(&self) -> Option<&str> {
        self.0.first().map(String::as_str)
    }

    pub fn list(&self, name: &str) -> Option<Vec<String>> {
        let text = self.get(name)?;
        let parts = text.split(',').map(str::trim).filter(|one| !one.is_empty());
        Some(parts.map(str::to_owned).collect())
    }

    /// Everything given as `--name key=value`.
    pub fn pairs(&self, name: &str) -> Vec<(String, String)> {
        let values = self.0.windows(2).filter(|pair| pair[0] == name);
        let split = |pair: &[String]| {
            let (key, value) = pair[1].split_once('=')?;
            Some((key.to_owned(), value.to_owned()))
        };
        values.filter_map(split).collect()
    }
}
