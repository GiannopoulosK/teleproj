use clap::Parser;
use std::path::{Path, PathBuf};
use std::fs;
use serde::{Deserialize, Serialize};

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// Add a new project path
    #[arg(short, long)]
    add: Option<String>,

    /// Give the project a custom name (use with --add)
    #[arg(short, long, requires = "add")]
    name: Option<String>,

    /// Remove a project by index
    #[arg(short, long)]
    remove: Option<String>,

    /// List saved projects
    #[arg(short, long)]
    list: bool,

    /// Jump to a project by index or name
    project: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Project {
    path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

impl Project {
    /// The custom name if one is set, otherwise the folder name.
    fn display_name(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| get_project_name(Path::new(&self.path)))
    }
}

#[derive(Serialize, Deserialize, Default, Debug)]
struct Config {
    #[serde(default)]
    projects: Vec<Project>,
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

fn parse_config(content: &str) -> Result<Config, toml::de::Error> {
    let raw: RawConfig = toml::from_str(content)?;
    let mut projects = raw.projects;
    for path in raw.paths {
        if !projects.iter().any(|p| p.path == path) {
            projects.push(Project { path, name: None });
        }
    }
    Ok(Config { projects })
}

fn get_config_path() -> PathBuf {
    let home = dirs::home_dir().expect("Could not find home directory");
    home.join(".teleproj.toml")
}

/// Reads the config at `path`. A missing file is an empty config; a file
/// that cannot be read or parsed is an error, so it is never overwritten.
fn read_config(path: &Path) -> Result<Config, String> {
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

fn load_config() -> Config {
    read_config(&get_config_path()).unwrap_or_else(|message| {
        eprintln!("Error: {}", message);
        std::process::exit(1);
    })
}

fn save_config(config: &Config) {
    let config_path = get_config_path();
    let content = toml::to_string_pretty(config)
        .expect("Failed to serialize config");
    
    fs::write(&config_path, content)
        .expect("Failed to write config file");
}

fn is_valid_path(path: &str) -> bool {
    Path::new(path).exists()
}

fn get_project_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("unknown")
        .to_string()
}

/// Checks that `name` can be used as a custom name for the project at `path`.
fn validate_name(config: &Config, name: &str, path: &str) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Name cannot be empty".to_string());
    }
    if name.parse::<usize>().is_ok() {
        return Err(format!(
            "Name '{}' is a number and would clash with project indices",
            name
        ));
    }
    let taken = config.projects.iter().any(|p| {
        p.path != path
            && p.name
                .as_deref()
                .is_some_and(|existing| existing.eq_ignore_ascii_case(name))
    });
    if taken {
        return Err(format!("Name '{}' is already used by another project", name));
    }
    Ok(())
}

fn add_path(path_str: &str, name: Option<&str>) {
    if !is_valid_path(path_str) {
        eprintln!("Error: The path '{}' does not exist.", path_str);
        std::process::exit(1);
    }

    let canonical_path = fs::canonicalize(path_str)
        .expect("Failed to canonicalize path");
    let path_string = canonical_path.display().to_string();

    let mut config = load_config();

    if let Some(name) = name {
        if let Err(message) = validate_name(&config, name, &path_string) {
            eprintln!("Error: {}", message);
            std::process::exit(1);
        }
    }

    // If the path is already saved, only update its name (when one was given)
    if let Some(existing) = config.projects.iter_mut().find(|p| p.path == path_string) {
        match name {
            Some(name) => {
                existing.name = Some(name.to_string());
                save_config(&config);
                println!("Named {} as '{}'", path_string, name);
            }
            None => println!("Path already exists: {}", path_string),
        }
        return;
    }

    config.projects.push(Project {
        path: path_string.clone(),
        name: name.map(str::to_string),
    });
    save_config(&config);
    match name {
        Some(name) => println!("Added path: {} as '{}'", path_string, name),
        None => println!("Added path: {}", path_string),
    }
}

fn get_projects() -> Vec<Project> {
    let config = load_config();
    config.projects
        .into_iter()
        .filter(|project| Path::new(&project.path).exists())
        .collect()
}

fn remove_path_by_index(index: usize) {
    let mut config = load_config();

    if index < config.projects.len() {
        let removed = config.projects.remove(index);
        save_config(&config);
        println!("Removed path: {}", removed.path);
    } else {
        eprintln!("Error: Index {} is out of range", index);
        std::process::exit(1);
    }
}

fn calculate_match_score(project_name: &str, query: &str) -> i32 {
    let project_lower = project_name.to_lowercase();
    let query_lower = query.to_lowercase();
    
    if project_lower == query_lower {
        return 1000;
    }
    
    if project_lower.starts_with(&query_lower) {
        return 500 + (query.len() as i32 * 10);
    }
    
    if project_lower.contains(&query_lower) {
        return 100 + (query.len() as i32 * 5);
    }
    
    let mut score = 0;
    let mut query_chars = query_lower.chars();
    let mut current_char = query_chars.next();
    
    for c in project_lower.chars() {
        if let Some(query_char) = current_char {
            if c == query_char {
                score += 1;
                current_char = query_chars.next();
            }
        }
    }
    
    if current_char.is_none() {
        score
    } else {
        0
    }
}

/// Scores a project against the query using both its custom name (if any)
/// and its folder name, keeping the better of the two.
fn project_match_score(project: &Project, query: &str) -> i32 {
    let folder_score = calculate_match_score(&get_project_name(Path::new(&project.path)), query);
    let name_score = project
        .name
        .as_deref()
        .map(|name| calculate_match_score(name, query))
        .unwrap_or(0);
    folder_score.max(name_score)
}

fn find_and_print_path(query: &str) {
    let projects = get_projects();

    if let Ok(index) = query.parse::<usize>() {
        if let Some(project) = projects.get(index) {
            println!("{}", project.path);
            return;
        }
    }

    // An exact custom-name match always wins
    if let Some(project) = projects.iter().find(|p| {
        p.name
            .as_deref()
            .is_some_and(|name| name.eq_ignore_ascii_case(query))
    }) {
        println!("{}", project.path);
        return;
    }

    let mut matches: Vec<(usize, &Project, i32)> = projects
        .iter()
        .enumerate()
        .filter_map(|(i, project)| {
            let score = project_match_score(project, query);
            if score > 0 {
                Some((i, project, score))
            } else {
                None
            }
        })
        .collect();
    
    matches.sort_by(|a, b| b.2.cmp(&a.2));
    
    match matches.len() {
        0 => {
            eprintln!("Error: No project found matching '{}'", query);
            std::process::exit(1);
        }
        1 => {
            println!("{}", matches[0].1.path);
        }
        _ => {
            eprintln!("Multiple projects match '{}'. Please choose:", query);
            for (i, (original_index, project, _score)) in matches.iter().take(5).enumerate() {
                eprintln!("  {}: {} (index {})", i, project.display_name(), original_index);
            }
            eprintln!("\nUse the specific index number to jump to a project.");
            std::process::exit(1);
        }
    }
}

fn main() {
    let args = Args::parse();

    if let Some(add_path_str) = args.add.as_ref() {
        add_path(add_path_str.as_str(), args.name.as_deref());
        return;
    }

    if let Some(remove_index) = args.remove.as_ref() {
        match remove_index.parse::<usize>() {
            Ok(index) => remove_path_by_index(index),
            Err(_) => {
                eprintln!("Error: Remove argument must be a valid number");
                std::process::exit(1);
            }
        }
        return;
    }

    if args.list {
        let projects = get_projects();
        if projects.is_empty() {
            println!("No paths saved yet. Use --add to add some!");
        } else {
            println!("Saved projects:");
            for (i, project) in projects.iter().enumerate() {
                println!("{}: {} ({})", i, project.display_name(), project.path);
            }
        }
        return;
    }

    if let Some(project) = args.project.as_ref() {
        find_and_print_path(project);
        return;
    }

    println!("Use --help for usage information");
}
#[cfg(test)]
mod tests {
    use super::*;

    fn project(path: &str, name: Option<&str>) -> Project {
        Project {
            path: path.to_string(),
            name: name.map(str::to_string),
        }
    }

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
        // Re-using the same name on the same project is fine
        assert!(validate_name(&config, "web", "/a/blog").is_ok());
        assert!(validate_name(&config, "tasks", "/a/todo").is_ok());
    }

    #[test]
    fn matches_on_custom_name_or_folder_name() {
        let p = project("/a/blog-app", Some("web"));
        assert!(project_match_score(&p, "web") > 0);
        assert!(project_match_score(&p, "blog") > 0);
        assert_eq!(project_match_score(&p, "xyz"), 0);
    }

    /// A unique, empty temp folder for one test.
    fn temp_dir(test: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("teleproj-test-{}-{}", std::process::id(), test));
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
        assert_eq!(read_config(&path).unwrap().projects, vec![project("/a/blog", None)]);
    }

    #[test]
    fn unknown_fields_are_rejected() {
        // e.g. a config written by a newer version
        assert!(parse_config("version = 2\n[[projects]]\npath = \"/a\"").is_err());
        assert!(parse_config("[[projects]]\npath = \"/a\"\nlast_used = 5").is_err());
    }
}
