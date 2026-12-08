use clap::{Parser, Subcommand, ValueEnum};
use std::path::{Path, PathBuf};
use std::fs;
use serde::{Deserialize, Serialize};

#[derive(Parser, Debug)]
#[command(version, about, long_about = None, disable_help_subcommand = true)]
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

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Print the shell function that makes `tp` cd into projects.
    /// Add `eval "$(teleproj init zsh)"` to your shell config.
    Init {
        /// The shell to generate the function for
        shell: Option<Shell>,
    },
}

#[derive(ValueEnum, Clone, Copy, Debug)]
enum Shell {
    Bash,
    Zsh,
}

/// Set by the shell function from `teleproj init`. When it is set, a jump
/// prints `CD_MARKER` + path, so the function only cds on a real jump.
const WRAPPER_ENV: &str = "TELEPROJ_WRAPPER";
const CD_MARKER: &str = "__teleproj_cd__:";

/// The `tp` function for bash and zsh. It cds only when teleproj marks its
/// output as a jump, and prints any other output unchanged.
const POSIX_INIT: &str = r#"tp() {
    local __tp_out __tp_status
    __tp_out="$(TELEPROJ_WRAPPER=1 command teleproj "$@")"
    __tp_status=$?
    case "$__tp_out" in
        __teleproj_cd__:*) cd -- "${__tp_out#__teleproj_cd__:}" ;;
        *) [ -n "$__tp_out" ] && printf '%s\n' "$__tp_out" ;;
    esac
    return $__tp_status
}
"#;

/// Shown when `teleproj init` is run without a shell.
fn missing_shell_message() -> String {
    let shells: Vec<String> = Shell::value_variants()
        .iter()
        .filter_map(|shell| shell.to_possible_value())
        .map(|value| value.get_name().to_string())
        .collect();
    format!(
        "Error: Choose a shell: teleproj init <SHELL>\n\
         Supported shells: {}\n\n\
         Add the line for your shell to its config file:\n  \
         eval \"$(teleproj init zsh)\"    # ~/.zshrc\n  \
         eval \"$(teleproj init bash)\"   # ~/.bashrc",
        shells.join(", ")
    )
}

fn init_script(shell: Shell) -> &'static str {
    match shell {
        Shell::Bash | Shell::Zsh => POSIX_INIT,
    }
}

/// What a jump prints: the bare path, or the path with the cd marker when
/// running inside the `tp` function.
fn jump_output(path: &str, in_wrapper: bool) -> String {
    if in_wrapper {
        format!("{}{}", CD_MARKER, path)
    } else {
        path.to_string()
    }
}

fn print_jump(path: &str) {
    let in_wrapper = std::env::var_os(WRAPPER_ENV).is_some();
    println!("{}", jump_output(path, in_wrapper));
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Project {
    path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

impl Project {
    fn exists(&self) -> bool {
        Path::new(&self.path).exists()
    }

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

/// All saved projects, including ones whose folder no longer exists, so the
/// indices shown by --list are the same ones --remove and jumps use.
fn get_projects() -> Vec<Project> {
    load_config().projects
}

/// The line --list prints for one project.
fn list_line(index: usize, project: &Project, exists: bool) -> String {
    let line = format!("{}: {} ({})", index, project.display_name(), project.path);
    if exists {
        line
    } else {
        format!("{} [missing]", line)
    }
}

fn exit_missing(index: usize, project: &Project) -> ! {
    eprintln!(
        "Error: The folder for '{}' no longer exists: {}\n\
         Remove it with `teleproj --remove {}`.",
        project.display_name(),
        project.path,
        index
    );
    std::process::exit(1);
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
            if !project.exists() {
                exit_missing(index, project);
            }
            print_jump(&project.path);
            return;
        }
    }

    // An exact custom-name match always wins
    if let Some((index, project)) = projects.iter().enumerate().find(|(_, p)| {
        p.name
            .as_deref()
            .is_some_and(|name| name.eq_ignore_ascii_case(query))
    }) {
        if !project.exists() {
            exit_missing(index, project);
        }
        print_jump(&project.path);
        return;
    }

    // Fuzzy matching skips missing folders but keeps the --list indices
    let mut matches: Vec<(usize, &Project, i32)> = projects
        .iter()
        .enumerate()
        .filter(|(_, project)| project.exists())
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
            print_jump(&matches[0].1.path);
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

    if let Some(Command::Init { shell }) = args.command {
        match shell {
            Some(shell) => print!("{}", init_script(shell)),
            None => {
                eprintln!("{}", missing_shell_message());
                std::process::exit(1);
            }
        }
        return;
    }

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
                println!("{}", list_line(i, project, project.exists()));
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
        assert!(validate_name(&config, "Init", "/a/todo").is_err());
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

    #[test]
    fn jump_output_is_marked_only_in_wrapper() {
        assert_eq!(jump_output("/a/blog", false), "/a/blog");
        assert_eq!(jump_output("/a/blog", true), "__teleproj_cd__:/a/blog");
    }

    #[test]
    fn init_script_matches_marker_and_env() {
        let script = init_script(Shell::Zsh);
        assert!(script.contains(CD_MARKER));
        assert!(script.contains(&format!("{}=1", WRAPPER_ENV)));
    }

    #[test]
    fn init_is_a_subcommand_and_projects_still_parse() {
        let args = Args::try_parse_from(["teleproj", "init", "bash"]).unwrap();
        assert!(matches!(args.command, Some(Command::Init { shell: Some(Shell::Bash) })));

        let args = Args::try_parse_from(["teleproj", "blog"]).unwrap();
        assert_eq!(args.project.as_deref(), Some("blog"));
        assert!(args.command.is_none());

        assert!(Args::try_parse_from(["teleproj", "init", "tcsh"]).is_err());

        let args = Args::try_parse_from(["teleproj", "init"]).unwrap();
        assert!(matches!(args.command, Some(Command::Init { shell: None })));
    }

    #[test]
    fn missing_shell_message_lists_every_shell() {
        let message = missing_shell_message();
        assert!(message.contains("Supported shells: bash, zsh"));
    }

    #[test]
    fn list_line_marks_missing_projects() {
        let p = project("/a/blog", Some("web"));
        assert_eq!(list_line(3, &p, true), "3: web (/a/blog)");
        assert_eq!(list_line(3, &p, false), "3: web (/a/blog) [missing]");
    }
}
