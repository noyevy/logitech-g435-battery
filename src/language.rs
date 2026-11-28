#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Language {
    #[default]
    Russian,
    English,
}

impl Language {
    pub fn text<'a>(self, russian: &'a str, english: &'a str) -> &'a str {
        match self {
            Self::Russian => russian,
            Self::English => english,
        }
    }

    pub fn load() -> Self {
        #[cfg(windows)]
        if let Ok(path) = preference_path()
            && let Ok(contents) = std::fs::read_to_string(path)
            && contents.trim() == "en"
        {
            return Self::English;
        }
        Self::default()
    }

    #[cfg(windows)]
    pub fn save(self) -> std::io::Result<()> {
        use std::fs;

        let path = preference_path()?;
        fs::create_dir_all(path.parent().expect("language preference directory"))?;
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        let result = fs::write(&temporary, self.text("ru\n", "en\n"))
            .and_then(|()| fs::rename(&temporary, &path));
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }
}

#[cfg(windows)]
fn preference_path() -> std::io::Result<std::path::PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| std::io::Error::other("LOCALAPPDATA is not set"))?;
    Ok(std::path::PathBuf::from(local)
        .join("g435-tray")
        .join("language"))
}
