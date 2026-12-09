use crate::config::{Project, get_config_path, get_project_name, get_projects, read_config};
use crate::shell::print_jump;
use std::path::Path;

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

/// Prints the completion names. Prints nothing on a bad config: an error
/// in the middle of a TAB press would only garble the prompt.
pub fn print_completion_names() {
    if let Ok(config) = read_config(&get_config_path()) {
        for name in completion_names(&config.projects, Project::exists) {
            println!("{}", name);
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

pub fn find_and_print_path(query: &str) {
    let projects = get_projects();

    if let Ok(index) = query.parse::<usize>()
        && let Some(project) = projects.get(index)
    {
        if !project.exists() {
            exit_missing(index, project);
        }
        print_jump(&project.path);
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

    matches.sort_by_key(|m| std::cmp::Reverse(m.2));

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
}
