mod cli;
mod config;
mod matching;
mod shell;

use clap::Parser;
use cli::{Args, Command};
use config::{Project, get_projects, load_config, save_config, validate_name};
use matching::{find_and_print_path, print_completion_names, resolve_error_message, resolve_exact};
use shell::{init_script, missing_shell_message};
use std::fs;
use std::io::{self, Write};
use std::path::Path;

fn is_valid_path(path: &str) -> bool {
    Path::new(path).exists()
}

fn add_path(path_str: &str, name: Option<&str>) {
    if !is_valid_path(path_str) {
        eprintln!("Error: The path '{}' does not exist.", path_str);
        std::process::exit(1);
    }

    let canonical_path = fs::canonicalize(path_str).expect("Failed to canonicalize path");
    let path_string = canonical_path.display().to_string();

    let mut config = load_config();

    if let Some(name) = name
        && let Err(message) = validate_name(&config, name, &path_string)
    {
        eprintln!("Error: {}", message);
        std::process::exit(1);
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
        ..Default::default()
    });
    save_config(&config);
    match name {
        Some(name) => println!("Added path: {} as '{}'", path_string, name),
        None => println!("Added path: {}", path_string),
    }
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

/// Indices of the projects whose folder is gone, in --list order.
fn missing_indices(projects: &[Project], exists: impl Fn(&Project) -> bool) -> Vec<usize> {
    projects
        .iter()
        .enumerate()
        .filter(|(_, p)| !exists(p))
        .map(|(i, _)| i)
        .collect()
}

/// Drops the projects at `indices`, keeping the rest in order.
fn remove_indices(projects: &mut Vec<Project>, indices: &[usize]) {
    let mut index = 0;
    projects.retain(|_| {
        let keep = !indices.contains(&index);
        index += 1;
        keep
    });
}

/// Whether a prompt answer means yes ("y" or "yes", any case).
fn is_yes(answer: &str) -> bool {
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// Removes every missing project after listing them and asking. The prompt
/// goes to stderr, since the `tp` function captures stdout.
fn prune_projects() {
    let mut config = load_config();
    let missing = missing_indices(&config.projects, Project::exists);
    if missing.is_empty() {
        println!("No missing projects to prune.");
        return;
    }

    eprintln!("These projects' folders no longer exist:");
    for &i in &missing {
        eprintln!("  {}", list_line(i, &config.projects[i], false));
    }
    eprint!("Remove {} project(s)? [y/N] ", missing.len());
    let _ = io::stderr().flush();
    let mut answer = String::new();
    let read = io::stdin().read_line(&mut answer);
    if !answer.ends_with('\n') {
        // No answer typed (Ctrl-D or empty stdin): end the prompt's line
        eprintln!();
    }
    if read.is_err() || !is_yes(&answer) {
        eprintln!("Nothing removed.");
        return;
    }

    remove_indices(&mut config.projects, &missing);
    save_config(&config);
    println!(
        "Removed {} missing project(s). Indices have changed; see --list.",
        missing.len()
    );
}

/// Removes the project `query` names: an index or an exact name.
fn remove_project(query: &str) {
    let mut config = load_config();

    match resolve_exact(&config.projects, query) {
        Ok(index) => {
            let removed = config.projects.remove(index);
            save_config(&config);
            println!("Removed path: {}", removed.path);
        }
        Err(error) => {
            eprintln!(
                "Error: {}",
                resolve_error_message(&error, &config.projects, query, "--remove")
            );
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

    if args.complete_names || args.complete_all_names {
        print_completion_names(args.complete_all_names);
        return;
    }

    if let Some(add_path_str) = args.add.as_ref() {
        add_path(add_path_str.as_str(), args.name.as_deref());
        return;
    }

    if let Some(query) = args.remove.as_ref() {
        remove_project(query);
        return;
    }

    if args.prune {
        prune_projects();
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
        find_and_print_path(project, args.subfolder.as_deref());
        return;
    }

    println!("Use --help for usage information");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::project;

    #[test]
    fn list_line_marks_missing_projects() {
        let p = project("/a/blog", Some("web"));
        assert_eq!(list_line(3, &p, true), "3: web (/a/blog)");
        assert_eq!(list_line(3, &p, false), "3: web (/a/blog) [missing]");
    }

    #[test]
    fn missing_indices_keep_list_order() {
        let projects = vec![
            project("/gone/a", None),
            project("/ok/b", None),
            project("/gone/c", None),
        ];
        let gone = |p: &Project| p.path.starts_with("/gone");
        assert_eq!(missing_indices(&projects, |p| !gone(p)), vec![0, 2]);
        assert!(missing_indices(&projects, |_| true).is_empty());
    }

    #[test]
    fn remove_indices_keeps_the_rest_in_order() {
        let mut projects = vec![
            project("/a", None),
            project("/b", Some("bee")),
            project("/c", None),
            project("/d", None),
        ];
        remove_indices(&mut projects, &[0, 2]);
        assert_eq!(
            projects,
            vec![project("/b", Some("bee")), project("/d", None)]
        );
    }

    #[test]
    fn only_y_or_yes_confirms() {
        for yes in ["y", "Y", "yes", "YES", " y\n"] {
            assert!(is_yes(yes), "{:?}", yes);
        }
        for no in ["", "\n", "n", "no", "yep", "maybe"] {
            assert!(!is_yes(no), "{:?}", no);
        }
    }
}
