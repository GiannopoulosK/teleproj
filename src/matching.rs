use crate::config::{Project, get_config_path, get_project_name, get_projects, read_config};
use crate::shell::print_jump;
use std::path::{Path, PathBuf};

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

/// The words shell completion offers for a project: the custom name and the
/// folder name of every project that `exists`, without case-insensitive
/// duplicates, in --list order.
fn completion_names(projects: &[Project], exists: impl Fn(&Project) -> bool) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for project in projects.iter().filter(|p| exists(p)) {
        let folder = get_project_name(Path::new(&project.path));
        for name in project.name.iter().chain(std::iter::once(&folder)) {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                names.push(name.clone());
            }
        }
    }
    names
}

/// Prints the completion names: only existing projects (for jumps), or all
/// of them (for --remove). Prints nothing on a bad config: an error in the
/// middle of a TAB press would only garble the prompt.
pub fn print_completion_names(include_missing: bool) {
    if let Ok(config) = read_config(&get_config_path()) {
        for name in completion_names(&config.projects, |p| include_missing || p.exists()) {
            println!("{}", name);
        }
    }
}

/// Why `resolve_exact` found no single project.
#[derive(Debug, PartialEq)]
pub enum ResolveError {
    IndexOutOfRange(usize),
    NotFound,
    /// More than one project has this folder name; their indices.
    Ambiguous(Vec<usize>),
}

/// Finds one project for a command that changes the config, such as
/// --remove. Never fuzzy: `query` must be an index, an exact custom name, or
/// a folder name only one project has (names ignore case). Missing projects
/// count too.
pub fn resolve_exact(projects: &[Project], query: &str) -> Result<usize, ResolveError> {
    if let Ok(index) = query.parse::<usize>() {
        return if index < projects.len() {
            Ok(index)
        } else {
            Err(ResolveError::IndexOutOfRange(index))
        };
    }

    if let Some(index) = projects.iter().position(|p| {
        p.name
            .as_deref()
            .is_some_and(|name| name.eq_ignore_ascii_case(query))
    }) {
        return Ok(index);
    }

    let by_folder: Vec<usize> = projects
        .iter()
        .enumerate()
        .filter(|(_, p)| get_project_name(Path::new(&p.path)).eq_ignore_ascii_case(query))
        .map(|(i, _)| i)
        .collect();
    match by_folder.as_slice() {
        [] => Err(ResolveError::NotFound),
        [index] => Ok(*index),
        _ => Err(ResolveError::Ambiguous(by_folder)),
    }
}

/// The error message for a failed `resolve_exact`, without the `Error: `
/// prefix. `action` is the command, e.g. "--remove".
pub fn resolve_error_message(
    error: &ResolveError,
    projects: &[Project],
    query: &str,
    action: &str,
) -> String {
    match error {
        ResolveError::IndexOutOfRange(index) => format!("Index {} is out of range", index),
        ResolveError::NotFound => format!(
            "No project is named '{}'. {} needs an index, or an exact custom or \
             folder name; see --list.",
            query, action
        ),
        ResolveError::Ambiguous(indices) => {
            let lines: Vec<String> = indices
                .iter()
                .map(|&i| format!("  {}: {}", i, projects[i].path))
                .collect();
            format!(
                "More than one project has the folder name '{}':\n{}\n\
                 Use the index instead, e.g. `teleproj {} {}`.",
                query,
                lines.join("\n"),
                action,
                indices[0]
            )
        }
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
        if let Some(query_char) = current_char
            && c == query_char
        {
            score += 1;
            current_char = query_chars.next();
        }
    }

    if current_char.is_none() { score } else { 0 }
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

/// The folder to jump to for `subfolder` inside the project at
/// `project_path`. It must be a relative path to a folder that exists.
fn subfolder_target(project_path: &Path, subfolder: &str) -> Result<PathBuf, String> {
    if Path::new(subfolder).is_absolute() {
        return Err(format!(
            "'{}' is an absolute path; give a folder inside the project",
            subfolder
        ));
    }
    let target = project_path.join(subfolder.trim_end_matches('/'));
    if target.is_dir() {
        Ok(target)
    } else {
        Err(format!(
            "There is no folder '{}' in {}",
            subfolder,
            project_path.display()
        ))
    }
}

/// Jumps to the project at `project_path`, or to `subfolder` inside it.
fn jump(project_path: &str, subfolder: Option<&str>) {
    let Some(subfolder) = subfolder else {
        print_jump(project_path);
        return;
    };
    match subfolder_target(Path::new(project_path), subfolder) {
        Ok(target) => print_jump(&target.display().to_string()),
        Err(message) => {
            eprintln!("Error: {}", message);
            std::process::exit(1);
        }
    }
}

/// Jumps to the project `query` picks (index, custom name, or fuzzy match),
/// or to `subfolder` inside it.
pub fn find_and_print_path(query: &str, subfolder: Option<&str>) {
    let projects = get_projects();

    if let Ok(index) = query.parse::<usize>()
        && let Some(project) = projects.get(index)
    {
        if !project.exists() {
            exit_missing(index, project);
        }
        jump(&project.path, subfolder);
        return;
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
        jump(&project.path, subfolder);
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

    matches.sort_by_key(|m| std::cmp::Reverse(m.2));

    match matches.len() {
        0 => {
            eprintln!("Error: No project found matching '{}'", query);
            std::process::exit(1);
        }
        1 => {
            jump(&matches[0].1.path, subfolder);
        }
        _ => {
            eprintln!("Multiple projects match '{}'. Please choose:", query);
            for (i, (original_index, project, _score)) in matches.iter().take(5).enumerate() {
                eprintln!(
                    "  {}: {} (index {})",
                    i,
                    project.display_name(),
                    original_index
                );
            }
            eprintln!("\nUse the specific index number to jump to a project.");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{parse_config, project};

    #[test]
    fn matches_on_custom_name_or_folder_name() {
        let p = project("/a/blog-app", Some("web"));
        assert!(project_match_score(&p, "web") > 0);
        assert!(project_match_score(&p, "blog") > 0);
        assert_eq!(project_match_score(&p, "xyz"), 0);
    }

    #[test]
    fn completion_names_offer_custom_and_folder_names() {
        let projects = vec![
            project("/a/blog-app", Some("web")),
            project("/a/todo", None),
        ];
        assert_eq!(
            completion_names(&projects, |_| true),
            vec!["web", "blog-app", "todo"]
        );
    }

    #[test]
    fn completion_names_skip_missing_projects() {
        let projects = vec![
            project("/a/blog", None),
            project("/gone/todo", Some("tasks")),
        ];
        let names = completion_names(&projects, |p| !p.path.starts_with("/gone"));
        assert_eq!(names, vec!["blog"]);
    }

    #[test]
    fn completion_names_have_no_duplicates() {
        let projects = vec![
            project("/a/blog", Some("Blog")),
            project("/b/blog", None),
            project("/c/api", None),
            project("/d/api", None),
        ];
        assert_eq!(completion_names(&projects, |_| true), vec!["Blog", "api"]);
    }

    #[test]
    fn completion_names_read_legacy_config() {
        let config = parse_config(r#"paths = ["/a/blog", "/a/todo"]"#).unwrap();
        assert_eq!(
            completion_names(&config.projects, |_| true),
            vec!["blog", "todo"]
        );
    }

    fn remove_fixture() -> Vec<Project> {
        vec![
            project("/a/blog-app", Some("web")),
            project("/a/api", None),
            project("/b/api", None),
            project("/a/todo", None),
            project("/x/web", None),
        ]
    }

    #[test]
    fn resolve_exact_by_index() {
        let projects = remove_fixture();
        assert_eq!(resolve_exact(&projects, "3"), Ok(3));
        assert_eq!(
            resolve_exact(&projects, "5"),
            Err(ResolveError::IndexOutOfRange(5))
        );
    }

    #[test]
    fn resolve_exact_by_custom_or_folder_name_ignoring_case() {
        let projects = remove_fixture();
        assert_eq!(resolve_exact(&projects, "WEB"), Ok(0));
        assert_eq!(resolve_exact(&projects, "blog-app"), Ok(0));
        assert_eq!(resolve_exact(&projects, "Todo"), Ok(3));
    }

    #[test]
    fn resolve_exact_prefers_custom_name_over_folder_name() {
        // "web" is project 0's custom name and project 4's folder name
        assert_eq!(resolve_exact(&remove_fixture(), "web"), Ok(0));
    }

    #[test]
    fn resolve_exact_is_never_fuzzy() {
        let projects = remove_fixture();
        assert_eq!(
            resolve_exact(&projects, "blog"),
            Err(ResolveError::NotFound)
        );
        assert_eq!(resolve_exact(&projects, "tod"), Err(ResolveError::NotFound));
        assert_eq!(resolve_exact(&projects, ""), Err(ResolveError::NotFound));
    }

    #[test]
    fn resolve_exact_rejects_shared_folder_names() {
        assert_eq!(
            resolve_exact(&remove_fixture(), "api"),
            Err(ResolveError::Ambiguous(vec![1, 2]))
        );
    }

    #[test]
    fn resolve_exact_finds_missing_projects() {
        // resolve_exact never checks the disk, so these paths do not exist
        let projects = vec![project("/does/not/exist/old-site", None)];
        assert_eq!(resolve_exact(&projects, "old-site"), Ok(0));
    }

    #[test]
    fn resolve_error_messages() {
        let projects = remove_fixture();
        let ambiguous = resolve_error_message(
            &ResolveError::Ambiguous(vec![1, 2]),
            &projects,
            "api",
            "--remove",
        );
        assert_eq!(
            ambiguous,
            "More than one project has the folder name 'api':\n  1: /a/api\n  2: /b/api\n\
             Use the index instead, e.g. `teleproj --remove 1`."
        );
        let not_found =
            resolve_error_message(&ResolveError::NotFound, &projects, "blog", "--remove");
        assert!(not_found.starts_with("No project is named 'blog'. --remove needs"));
        assert_eq!(
            resolve_error_message(
                &ResolveError::IndexOutOfRange(9),
                &projects,
                "9",
                "--remove"
            ),
            "Index 9 is out of range"
        );
    }

    #[test]
    fn completion_names_for_remove_include_missing_projects() {
        let projects = vec![
            project("/a/blog", None),
            project("/gone/todo", Some("tasks")),
        ];
        assert_eq!(
            completion_names(&projects, |_| true),
            vec!["blog", "tasks", "todo"]
        );
    }

    /// A project folder with a `src/components` subfolder, for one test.
    fn project_with_subfolders(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("teleproj-test-{}-{}", std::process::id(), test));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/components")).unwrap();
        std::fs::write(dir.join("README.md"), "").unwrap();
        dir
    }

    #[test]
    fn subfolder_target_joins_existing_folders() {
        let dir = project_with_subfolders("sub-ok");
        assert_eq!(subfolder_target(&dir, "src"), Ok(dir.join("src")));
        assert_eq!(
            subfolder_target(&dir, "src/components"),
            Ok(dir.join("src/components"))
        );
        // Shell completion leaves a trailing slash
        assert_eq!(
            subfolder_target(&dir, "src/components/"),
            Ok(dir.join("src/components"))
        );
    }

    #[test]
    fn subfolder_target_rejects_missing_folders_and_files() {
        let dir = project_with_subfolders("sub-missing");
        let message = subfolder_target(&dir, "docs").unwrap_err();
        assert_eq!(
            message,
            format!("There is no folder 'docs' in {}", dir.display())
        );
        assert!(subfolder_target(&dir, "README.md").is_err());
    }

    #[test]
    fn subfolder_target_rejects_absolute_paths() {
        let dir = project_with_subfolders("sub-absolute");
        let message = subfolder_target(&dir, "/etc").unwrap_err();
        assert!(message.contains("absolute path"));
    }
}
