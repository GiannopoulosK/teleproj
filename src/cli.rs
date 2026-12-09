use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser, Debug)]
#[command(version, about, long_about = None, disable_help_subcommand = true)]
pub struct Args {
    /// Add a new project path
    #[arg(short, long)]
    pub add: Option<String>,

    /// Give the project a custom name (use with --add)
    #[arg(short, long, requires = "add")]
    pub name: Option<String>,

    /// Remove a project by index or exact name
    #[arg(short, long, value_name = "INDEX|NAME")]
    pub remove: Option<String>,

    /// List saved projects
    #[arg(short, long)]
    pub list: bool,

    /// Remove every project whose folder no longer exists (asks first)
    #[arg(long)]
    pub prune: bool,

    /// Jump to a project by index or name
    pub project: Option<String>,

    /// Jump to this folder inside the project instead, e.g. src/components
    #[arg(value_name = "SUBFOLDER")]
    pub subfolder: Option<String>,

    /// Print the project names for shell completion, one per line
    #[arg(long, hide = true)]
    pub complete_names: bool,

    /// Like --complete-names, but including missing projects (for --remove)
    #[arg(long, hide = true)]
    pub complete_all_names: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Print the shell function that makes `tp` cd into projects.
    /// Add `eval "$(teleproj init zsh)"` to your shell config.
    Init {
        /// The shell to generate the function for
        shell: Option<Shell>,
    },
}

#[derive(ValueEnum, Clone, Copy, Debug)]
pub enum Shell {
    Bash,
    Zsh,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn init_is_a_subcommand_and_projects_still_parse() {
        let args = Args::try_parse_from(["teleproj", "init", "bash"]).unwrap();
        assert!(matches!(
            args.command,
            Some(Command::Init {
                shell: Some(Shell::Bash)
            })
        ));

        let args = Args::try_parse_from(["teleproj", "blog"]).unwrap();
        assert_eq!(args.project.as_deref(), Some("blog"));
        assert!(args.command.is_none());

        assert!(Args::try_parse_from(["teleproj", "init", "tcsh"]).is_err());

        let args = Args::try_parse_from(["teleproj", "init"]).unwrap();
        assert!(matches!(args.command, Some(Command::Init { shell: None })));
    }

    #[test]
    fn complete_names_flag_parses_and_is_hidden() {
        let args = Args::try_parse_from(["teleproj", "--complete-names"]).unwrap();
        assert!(args.complete_names);
        assert!(args.project.is_none());

        let args = Args::try_parse_from(["teleproj", "--complete-all-names"]).unwrap();
        assert!(args.complete_all_names);

        let help = Args::command().render_help().to_string();
        assert!(!help.contains("complete-names"));
        assert!(!help.contains("complete-all-names"));
    }

    #[test]
    fn project_takes_an_optional_subfolder() {
        let args = Args::try_parse_from(["teleproj", "blog", "src/components"]).unwrap();
        assert_eq!(args.project.as_deref(), Some("blog"));
        assert_eq!(args.subfolder.as_deref(), Some("src/components"));

        let args = Args::try_parse_from(["teleproj", "blog"]).unwrap();
        assert!(args.subfolder.is_none());

        // `init` is still a subcommand, not a project
        let args = Args::try_parse_from(["teleproj", "init", "zsh"]).unwrap();
        assert!(args.project.is_none());
        assert!(matches!(
            args.command,
            Some(Command::Init {
                shell: Some(Shell::Zsh)
            })
        ));
    }

    #[test]
    fn remove_takes_an_index_or_a_name() {
        let args = Args::try_parse_from(["teleproj", "--remove", "blog"]).unwrap();
        assert_eq!(args.remove.as_deref(), Some("blog"));
        let args = Args::try_parse_from(["teleproj", "-r", "2"]).unwrap();
        assert_eq!(args.remove.as_deref(), Some("2"));
    }
}
