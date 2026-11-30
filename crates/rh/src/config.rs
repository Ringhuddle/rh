//! Saved profiles: which server, and which API key, `rh` uses.
//!
//! The file is JSON at `$RH_CONFIG`, else `$XDG_CONFIG_HOME/ringhuddle/config.json`,
//! else `~/.config/ringhuddle/config.json`. It holds API keys, so it is written
//! readable by its owner only. A file that exists but can't be read is an
//! error rather than an empty config, so a typo never silently signs `rh` out.
//!
//! What applies, first match wins:
//! - profile: `--profile`, `RH_PROFILE`, the file's `default_profile`, `"default"`;
//! - server: `--base-url`, `RH_BASE_URL`, the profile's `base_url`, ringhuddle.com;
//! - key: `RH_API_KEY`, the profile's `api_key`.

use crate::{Exit, Failure, Io, Outcome, DEFAULT_BASE_URL};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_profile: Option<String>,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

/// The profile, server and key one command runs with.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub profile: String,
    pub base_url: String,
    pub api_key: Option<String>,
}

fn config_error(message: String) -> Failure {
    Failure::new(Exit::Failed, "config_error", message)
}

/// The process's environment, read once at startup and handed to
/// [`crate::run`] in [`Io::env`]; nothing else in `rh` reads the environment.
pub fn process_env() -> BTreeMap<String, String> {
    std::env::vars().collect()
}

pub fn path(io: &Io<'_>) -> Outcome<PathBuf> {
    if let Some(p) = io.var("RH_CONFIG") {
        return Ok(PathBuf::from(p));
    }
    let base = match (io.var("XDG_CONFIG_HOME"), io.var("HOME")) {
        (Some(xdg), _) => PathBuf::from(xdg),
        (None, Some(home)) => PathBuf::from(home).join(".config"),
        (None, None) => {
            return Err(config_error(
                "Can't tell where to keep the config: set HOME or RH_CONFIG".into(),
            ))
        }
    };
    Ok(base.join("ringhuddle").join("config.json"))
}

pub fn load(io: &Io<'_>) -> Outcome<Config> {
    let path = path(io)?;
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|e| config_error(format!("{} isn't a valid rh config: {e}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(config_error(format!("Can't read {}: {e}", path.display()))),
    }
}

pub fn save(io: &Io<'_>, config: &Config) -> Outcome<PathBuf> {
    let path = path(io)?;
    let fail = |e: std::io::Error| config_error(format!("Can't write {}: {e}", path.display()));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let text = serde_json::to_string_pretty(config).expect("a config serializes");
    // Written beside the file and renamed over it, so a failed write never
    // leaves half a config; created owner-only before any key is in it.
    let tmp = path.with_extension("json.tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&tmp).map_err(fail)?;
    std::io::Write::write_all(&mut file, text.as_bytes()).map_err(fail)?;
    file.sync_all().map_err(fail)?;
    std::fs::rename(&tmp, &path).map_err(fail)?;
    Ok(path)
}

pub fn profile_name(config: &Config, flag: Option<&str>, io: &Io<'_>) -> String {
    flag.map(str::to_string)
        .or_else(|| io.var("RH_PROFILE").map(str::to_string))
        .or_else(|| config.default_profile.clone())
        .unwrap_or_else(|| "default".into())
}

pub fn resolve(
    config: &Config,
    profile_flag: Option<&str>,
    base_url_flag: Option<&str>,
    io: &Io<'_>,
) -> Target {
    let profile = profile_name(config, profile_flag, io);
    let saved = config.profiles.get(&profile).cloned().unwrap_or_default();
    let base_url = base_url_flag
        .map(str::to_string)
        .or_else(|| io.var("RH_BASE_URL").map(str::to_string))
        .or(saved.base_url)
        .unwrap_or_else(|| DEFAULT_BASE_URL.into())
        .trim_end_matches('/')
        .to_string();
    let api_key = io
        .var("RH_API_KEY")
        .map(|k| k.trim().to_string())
        .or(saved.api_key);
    Target {
        profile,
        base_url,
        api_key,
    }
}

/// A key as the account page shows it: enough to tell keys apart, not to use one.
pub fn mask(key: &str) -> String {
    match key.get(..16) {
        Some(prefix) if key.len() > 24 => format!("{prefix}..."),
        _ => "****".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_env<R>(vars: &[(&str, &str)], f: impl FnOnce(&Io<'_>) -> R) -> R {
        let (mut stdin, mut out, mut err) = (&b""[..], Vec::new(), Vec::new());
        let io = Io {
            env: vars
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            stdin: &mut stdin,
            stdin_is_terminal: false,
            out: &mut out,
            err: &mut err,
        };
        f(&io)
    }

    fn config() -> Config {
        Config {
            default_profile: Some("work".into()),
            profiles: [
                (
                    "work".to_string(),
                    Profile {
                        api_key: Some("rh_live_work".into()),
                        base_url: Some("https://staging.example/".into()),
                    },
                ),
                (
                    "home".to_string(),
                    Profile {
                        api_key: Some("rh_live_home".into()),
                        base_url: None,
                    },
                ),
            ]
            .into(),
        }
    }

    #[test]
    fn the_flag_beats_the_environment_beats_the_file() {
        let c = config();
        with_env(&[], |io| {
            let t = resolve(&c, None, None, io);
            assert_eq!(t.profile, "work");
            assert_eq!(t.base_url, "https://staging.example");
            assert_eq!(t.api_key.as_deref(), Some("rh_live_work"));
        });
        with_env(
            &[
                ("RH_PROFILE", "home"),
                ("RH_API_KEY", " rh_live_env \n"),
                ("RH_BASE_URL", "http://env"),
            ],
            |io| {
                let t = resolve(&c, None, None, io);
                assert_eq!(t.profile, "home");
                assert_eq!(t.base_url, "http://env");
                assert_eq!(t.api_key.as_deref(), Some("rh_live_env"));
                let t = resolve(&c, Some("work"), Some("http://flag"), io);
                assert_eq!(t.profile, "work");
                assert_eq!(t.base_url, "http://flag");
            },
        );
        with_env(&[("RH_PROFILE", "home")], |io| {
            assert_eq!(resolve(&c, None, None, io).base_url, DEFAULT_BASE_URL);
        });
    }

    #[test]
    fn the_config_lives_where_xdg_says() {
        with_env(&[("HOME", "/h")], |io| {
            assert_eq!(
                path(io).unwrap(),
                PathBuf::from("/h/.config/ringhuddle/config.json")
            );
        });
        with_env(&[("HOME", "/h"), ("XDG_CONFIG_HOME", "/x")], |io| {
            assert_eq!(
                path(io).unwrap(),
                PathBuf::from("/x/ringhuddle/config.json")
            );
        });
        with_env(&[], |io| {
            assert_eq!(path(io).unwrap_err().error, "config_error");
        });
    }

    #[test]
    fn a_saved_config_reads_back_and_only_its_owner_can_read_it() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/rh-config-unit");
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("nested").join("config.json");
        let file_str = file.to_str().unwrap().to_string();
        with_env(&[("RH_CONFIG", &file_str)], |io| {
            assert_eq!(load(io).unwrap(), Config::default());
            save(io, &config()).unwrap();
            assert_eq!(load(io).unwrap(), config());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&file).unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o600);
            }
            std::fs::write(&file, "{not json").unwrap();
            assert_eq!(load(io).unwrap_err().error, "config_error");
        });
    }

    #[test]
    fn a_masked_key_shows_only_its_prefix() {
        let key = format!("rh_live_{}", "a".repeat(64));
        assert_eq!(mask(&key), "rh_live_aaaaaaaa...");
        assert_eq!(mask("short"), "****");
    }
}
