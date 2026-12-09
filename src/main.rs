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
}
