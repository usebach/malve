//! Writes settings back into the config file, changing only the values so the
//! comments people read (and add) stay where they are.

use std::fs;
use std::path::Path;

use toml_edit::{DocumentMut, Item, Table, Value};

use super::{Settings, TEMPLATE};

impl Settings {
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let shown = path.display();
        self.validate()?;
        let existing = fs::read_to_string(path).unwrap_or_else(|_| TEMPLATE.to_string());
        let text = self.merged_into(&existing)?;
        let write = || -> std::io::Result<()> {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            // Written aside first: a crash must not leave half a file.
            let partial = path.with_extension("toml.part");
            fs::write(&partial, &text)?;
            fs::rename(&partial, path)
        };
        write().map_err(|e| format!("Could not write {shown}: {e}"))
    }

    fn merged_into(&self, existing: &str) -> Result<String, String> {
        // A broken file is replaced by a fresh one with our values.
        let mut document: DocumentMut = existing
            .parse()
            .or_else(|_| TEMPLATE.parse())
            .map_err(|e| format!("Could not prepare the config file: {e}"))?;
        let ours = toml::to_string(self).map_err(|e| format!("Could not write settings: {e}"))?;
        let ours: DocumentMut = ours
            .parse()
            .map_err(|e| format!("Could not write settings: {e}"))?;
        for (name, section) in ours.iter() {
            let Some(section) = section.as_table() else {
                continue;
            };
            if !document.contains_table(name) {
                document.insert(name, Item::Table(Table::new()));
            }
            let Some(target) = document.get_mut(name).and_then(Item::as_table_mut) else {
                continue;
            };
            for (key, item) in section.iter() {
                let Some(mut value) = item.as_value().cloned() else {
                    continue;
                };
                if let Some(old) = target.get(key).and_then(Item::as_value) {
                    if same(old, &value) {
                        continue;
                    }
                    *value.decor_mut() = old.decor().clone();
                }
                match target.get_mut(key) {
                    Some(slot) => *slot = Item::Value(value),
                    None => {
                        target.insert(key, Item::Value(value));
                    }
                }
            }
        }
        Ok(document.to_string())
    }
}

/// Equal in meaning, however it is spelled.
fn same(a: &Value, b: &Value) -> bool {
    match (a.as_str(), b.as_str()) {
        (Some(a), Some(b)) => a == b,
        _ => {
            a.as_integer() == b.as_integer()
                && a.as_bool() == b.as_bool()
                && a.as_str() == b.as_str()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_settings_leave_the_file_as_it_was() {
        let merged = Settings::default().merged_into(TEMPLATE).unwrap();
        assert_eq!(merged, TEMPLATE);
    }

    #[test]
    fn changes_values_and_keeps_comments() {
        let mine = TEMPLATE.replace("fps = 60", "fps = 60 # my note");
        let mut settings = Settings::default();
        settings.capture.fps = 120;
        settings.output.folder = r"D:\Clips".into();
        let merged = settings.merged_into(&mine).unwrap();
        assert!(merged.contains("fps = 120 # my note"), "{merged}");
        assert!(merged.contains("# How much of the past a saved clip contains"));
        let read = Settings::parse(&merged).unwrap();
        assert_eq!(read.capture.fps, 120);
        assert_eq!(read.output.folder, Path::new(r"D:\Clips"));
    }

    #[test]
    fn adds_sections_an_old_file_does_not_have() {
        let merged = Settings::default()
            .merged_into("[capture]\nfps = 30\n")
            .unwrap();
        assert_eq!(Settings::parse(&merged).unwrap().capture.fps, 60);
        assert!(merged.contains("[hotkeys]"));
    }
}
