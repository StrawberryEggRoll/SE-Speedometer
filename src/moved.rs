//! Up to version 2.1.1 this mod was called Speedometer, and so was its folder. PengVIn files a mod's settings under the name of
//! its folder, so the ones from before are copied over here, before PengVIn reads them.

use std::path::Path;
use std::{fs, io};

const OLD: &str = "speedometer";

/// The value of `key` in a plain TOML file, as it's written there.
fn value<'a>(toml: &'a str, key: &str) -> Option<&'a str> {
    toml.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim().trim_matches('"') == key).map(|(_, v)| v.trim())
}

/// The old version is still in the mods folder and switched on, so PengVIn starts it too. `data` is this mod's own data folder,
/// `<mods>/.pengvin/data/<name of its folder>`.
pub fn old_one_runs(data: &Path) -> bool {
    let Some(mods) = data.ancestors().nth(3).filter(|_| !data.ends_with(OLD)) else { return false };
    let Ok(manifest) = fs::read_to_string(mods.join(OLD).join("mod.toml")) else { return false };
    // Speedometer by jackonick has a folder of the same name. It's another mod, and may run next to this one.
    if !value(&manifest, "author").is_some_and(|a| a.contains("StrawberryEggRoll")) {
        return false;
    }
    let state = fs::read_to_string(mods.join(".pengvin/state.toml")).unwrap_or_default();
    // What the player switched counts, else what the mod came with.
    value(&state, OLD).or_else(|| value(&manifest, "enabled")) == Some("true")
}

/// Copies the old version's settings to this one's place, if there are none yet. Returns whether it did.
pub fn bring_settings(data: &Path) -> io::Result<bool> {
    let (Some(pengvin), Some(name)) = (data.ancestors().nth(2), data.file_name()) else { return Ok(false) };
    let file = |of: &str| pengvin.join("config").join(format!("{of}.toml"));
    let (from, to) = (file(OLD), file(&name.to_string_lossy()));
    if from == to || to.exists() {
        return Ok(false);
    }
    // jackonick's Speedometer keeps its settings in the same file, but it has no "show".
    match fs::read_to_string(from) {
        Ok(settings) if value(&settings, "show").is_some() => fs::write(to, settings).map(|()| true),
        _ => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A mods folder of its own; `files` are paths in it with what's in them.
    struct Mods(PathBuf);

    impl Mods {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let mods = Self(std::env::temp_dir().join(format!("se-speedometer-{name}-{}", std::process::id())));
            let _ = fs::remove_dir_all(&mods.0);
            fs::create_dir_all(mods.data()).unwrap();
            for (path, text) in files {
                let path = mods.0.join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
            mods
        }
        fn data(&self) -> PathBuf {
            self.0.join(".pengvin/data/se-speedometer")
        }
        fn settings(&self, of: &str) -> Option<String> {
            fs::read_to_string(self.0.join(format!(".pengvin/config/{of}.toml"))).ok()
        }
    }

    impl Drop for Mods {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const OURS: &str = "name = \"Speedometer\"\nauthor = \"StrawberryEggRoll\"\nenabled = true\n";
    const JACKONICKS: &str = "name = \"Speedometer\"\nauthor = \"jackonick (PengVIn port)\"\nenabled = true\n";
    const SETTINGS: &str = "compass = 2\ncompass_position = 0\ncorner = false\ndigital_size = 1\nshow = true\nunits = 1\n";

    #[test]
    fn the_settings_come_along_once() {
        let mods = Mods::new("settings", &[(".pengvin/config/speedometer.toml", SETTINGS)]);
        assert!(bring_settings(&mods.data()).unwrap());
        assert_eq!(
            (mods.settings("se-speedometer").as_deref(), mods.settings("speedometer").as_deref()),
            (Some(SETTINGS), Some(SETTINGS))
        );
        fs::write(mods.0.join(".pengvin/config/se-speedometer.toml"), "units = 0").unwrap();
        assert!(!bring_settings(&mods.data()).unwrap());
        assert_eq!(mods.settings("se-speedometer").as_deref(), Some("units = 0"), "what's there already stays");
    }

    #[test]
    fn nothing_comes_from_another_mod_or_from_nowhere() {
        for files in [
            &[][..],
            &[(".pengvin/config/speedometer.toml", "demo_on_foot = false\nenabled = true\nlayout = 0\nscale = 1.0\nunits = 0\n")],
        ] {
            let mods = Mods::new("nothing", files);
            assert!(!bring_settings(&mods.data()).unwrap());
            assert_eq!(mods.settings("se-speedometer"), None);
        }
    }

    #[test]
    fn a_folder_with_the_old_name_keeps_its_own_settings() {
        let mods = Mods::new("same", &[("speedometer/mod.toml", OURS), (".pengvin/config/speedometer.toml", SETTINGS)]);
        let data = mods.data().with_file_name("speedometer");
        assert!(!bring_settings(&data).unwrap() && !old_one_runs(&data));
        assert_eq!(mods.settings("speedometer").as_deref(), Some(SETTINGS));
    }

    #[test]
    fn only_the_old_version_counts_and_only_while_its_on() {
        let on = |name, files: &[(&str, &str)]| old_one_runs(&Mods::new(name, files).data());
        let state = ".pengvin/state.toml";
        assert!(!on("none", &[]));
        assert!(on("came-on", &[("speedometer/mod.toml", OURS)]));
        assert!(on(
            "on",
            &[("speedometer/mod.toml", &OURS.replace("true", "false")), (state, "[enabled]\nvise = false\nspeedometer = true\n")]
        ));
        assert!(!on(
            "off",
            &[("speedometer/mod.toml", OURS), (state, "[enabled]\nse-speedometer = true\nspeedometer = false\n")]
        ));
        assert!(!on("jackonick", &[("speedometer/mod.toml", JACKONICKS), (state, "[enabled]\nspeedometer = true\n")]));
        assert!(!on("gone", &[(state, "[enabled]\nspeedometer = true\n")]));
    }
}
