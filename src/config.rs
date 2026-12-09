use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Project {
    pub fn exists(&self) -> bool {
        Path::new(&self.path).exists()
    }

    /// The custom name if one is set, otherwise the folder name.
    pub fn display_name(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| get_project_name(Path::new(&self.path)))
    }
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Config {
    #[serde(default)]
    pub projects: Vec<Project>,
}

/// On-disk format. Older versions stored a plain `paths = [...]` list;
/// those entries are read and migrated into `projects` on load.
///
/// Unknown fields are rejected rather than ignored: a config written by a
/// newer version must not be read as empty and then overwritten.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    projects: Vec<Project>,
}

pub fn parse_config(content: &str) -> Result<Config, toml::de::Error> {
    let raw: RawConfig = toml::from_str(content)?;
    let mut projects = raw.projects;
    for path in raw.paths {
        if !projects.iter().any(|p| p.path == path) {
            projects.push(Project { path, name: None });
        }
    }
    Ok(Config { projects })
}

pub fn get_config_path() -> PathBuf {
    let home = dirs::home_dir().expect("Could not find home directory");
    home.join(".teleproj.toml")
}

/// Reads the config at `path`. A missing file is an empty config; a file
/// that cannot be read or parsed is an error, so it is never overwritten.
pub fn read_config(path: &Path) -> Result<Config, String> {
    if !path.exists() {
        return Ok(Config::default());
    }
    let content = fs::read_to_string(path)
        .map_err(|e| format!("Could not read {}: {}", path.display(), e))?;
    parse_config(&content).map_err(|e| {
        format!(
            "Could not parse {}:\n{}\nFix or remove the file; it was left unchanged.",
            path.display(),
            e
        )
    })
}

pub fn load_config() -> Config {
    read_config(&get_config_path()).unwrap_or_else(|message| {
        eprintln!("Error: {}", message);
        std::process::exit(1);
    })
}

/// Replaces the file at `path` with `content` so that a crash or full disk
/// leaves either the old file or the new one, never a half-written one:
/// write a temp file next to it, flush it to disk, then rename it over.
/// A symlinked config (e.g. into a dotfiles repo) stays a symlink: the
/// file it points to is replaced instead.
fn write_atomically(path: &Path, content: &str) -> io::Result<()> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let file_name = target
        .file_name()
        .ok_or_else(|| io::Error::other("config path has no file name"))?
        .to_string_lossy();
    let temp = target.with_file_name(format!("{}.tmp-{}", file_name, std::process::id()));

    let result = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temp, &target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

pub fn save_config(config: &Config) {
    let config_path = get_config_path();
    let content = toml::to_string_pretty(config).expect("Failed to serialize config");

    write_atomically(&config_path, &content).expect("Failed to write config file");
}

pub fn get_project_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("unknown")
        .to_string()
}

/// Checks that `name` can be used as a custom name for the project at `path`.
pub fn validate_name(config: &Config, name: &str, path: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Name cannot be empty".to_string());
    }
    if name.parse::<usize>().is_ok() {
        return Err(format!(
            "Name '{}' is a number and would clash with project indices",
            name
        ));
    }
    if name.eq_ignore_ascii_case("init") {
        return Err("Name 'init' is reserved for the `teleproj init` command".to_string());
    }
    let taken = config.projects.iter().any(|p| {
        p.path != path
            && p.name
                .as_deref()
                .is_some_and(|existing| existing.eq_ignore_ascii_case(name))
    });
    if taken {
        return Err(format!(
            "Name '{}' is already used by another project",
            name
        ));
    }
    Ok(())
}

/// All saved projects, including ones whose folder no longer exists, so the
/// indices shown by --list are the same ones --remove and jumps use.
pub fn get_projects() -> Vec<Project> {
    load_config().projects
}

/// A project for tests.
#[cfg(test)]
pub fn project(path: &str, name: Option<&str>) -> Project {
    Project {
        path: path.to_string(),
        name: name.map(str::to_string),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_paths_format() {
        let config = parse_config(r#"paths = ["/a/blog", "/a/todo"]"#).unwrap();
        assert_eq!(
            config.projects,
            vec![project("/a/blog", None), project("/a/todo", None)]
        );
    }

    #[test]
    fn parses_projects_with_names() {
        let content = r#"
            [[projects]]
            path = "/a/blog"
            name = "web"

            [[projects]]
            path = "/a/todo"
        "#;
        let config = parse_config(content).unwrap();
        assert_eq!(
            config.projects,
            vec![project("/a/blog", Some("web")), project("/a/todo", None)]
        );
    }

    #[test]
    fn legacy_paths_are_not_duplicated() {
        let content = r#"
            paths = ["/a/blog"]
            [[projects]]
            path = "/a/blog"
            name = "web"
        "#;
        let config = parse_config(content).unwrap();
        assert_eq!(config.projects, vec![project("/a/blog", Some("web"))]);
    }

    #[test]
    fn saved_config_round_trips() {
        let config = Config {
            projects: vec![project("/a/blog", Some("web")), project("/a/todo", None)],
        };
        let content = toml::to_string_pretty(&config).unwrap();
        assert_eq!(parse_config(&content).unwrap().projects, config.projects);
    }

    #[test]
    fn display_name_prefers_custom_name() {
        assert_eq!(project("/a/blog", Some("web")).display_name(), "web");
        assert_eq!(project("/a/blog", None).display_name(), "blog");
    }

    #[test]
    fn validate_name_rules() {
        let config = Config {
            projects: vec![project("/a/blog", Some("web"))],
        };
        assert!(validate_name(&config, "", "/a/todo").is_err());
        assert!(validate_name(&config, "42", "/a/todo").is_err());
        assert!(validate_name(&config, "WEB", "/a/todo").is_err());
        assert!(validate_name(&config, "Init", "/a/todo").is_err());
        // Re-using the same name on the same project is fine
        assert!(validate_name(&config, "web", "/a/blog").is_ok());
        assert!(validate_name(&config, "tasks", "/a/todo").is_ok());
    }

    /// A unique, empty temp folder for one test.
    fn temp_dir(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("teleproj-test-{}-{}", std::process::id(), test));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_config_file_is_empty() {
        let path = temp_dir("missing").join(".teleproj.toml");
        assert!(read_config(&path).unwrap().projects.is_empty());
    }

    #[test]
    fn invalid_config_file_is_an_error() {
        let path = temp_dir("invalid").join(".teleproj.toml");
        fs::write(&path, "this is not = = toml").unwrap();
        let message = read_config(&path).unwrap_err();
        assert!(message.contains("left unchanged"));
        // The file itself is untouched
        assert_eq!(fs::read_to_string(&path).unwrap(), "this is not = = toml");
    }

    #[test]
    fn valid_config_file_is_read() {
        let path = temp_dir("valid").join(".teleproj.toml");
        fs::write(&path, "[[projects]]\npath = \"/a/blog\"\n").unwrap();
        assert_eq!(
            read_config(&path).unwrap().projects,
            vec![project("/a/blog", None)]
        );
    }

    #[test]
    fn unknown_fields_are_rejected() {
        // e.g. a config written by a newer version
        assert!(parse_config("version = 2\n[[projects]]\npath = \"/a\"").is_err());
        assert!(parse_config("[[projects]]\npath = \"/a\"\nlast_used = 5").is_err());
    }

    #[test]
    fn write_atomically_creates_and_replaces_the_file() {
        let dir = temp_dir("atomic");
        let path = dir.join(".teleproj.toml");
        write_atomically(&path, "first").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "first");
        write_atomically(&path, "second").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        // No temp file is left behind
        let names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![".teleproj.toml"]);
    }

    #[cfg(unix)]
    #[test]
    fn write_atomically_keeps_a_symlinked_config() {
        let dir = temp_dir("atomic-symlink");
        let real = dir.join("dotfiles-teleproj.toml");
        let link = dir.join(".teleproj.toml");
        fs::write(&real, "old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        write_atomically(&link, "new").unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&real).unwrap(), "new");
    }

    #[test]
    fn write_atomically_leaves_the_old_file_on_failure() {
        let dir = temp_dir("atomic-fail");
        let path = dir.join(".teleproj.toml");
        fs::write(&path, "old").unwrap();
        // A folder where the temp file would go makes the write fail
        let temp = dir.join(format!(".teleproj.toml.tmp-{}", std::process::id()));
        fs::create_dir(&temp).unwrap();

        assert!(write_atomically(&path, "new").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "old");
    }
}
