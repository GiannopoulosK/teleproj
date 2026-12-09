use crate::cli::Shell;
use clap::ValueEnum;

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

/// Bash completion for `tp` and `teleproj`: the first argument completes
/// project names (ignoring case), the second completes folders inside that
/// project, `--remove` completes names including missing projects, and
/// `--add` uses bash's own file completion.
///
/// The project folder comes from a plain `teleproj <project>`, which only
/// prints the path: outside the `tp` function a jump changes nothing.
const BASH_COMPLETION: &str = r#"_teleproj_complete() {
    local cur="${COMP_WORDS[COMP_CWORD]}" prev="${COMP_WORDS[COMP_CWORD-1]}"
    local flag name quoted dir
    COMPREPLY=()
    case "$prev" in
        -a|--add) compopt -o default 2>/dev/null; return 0 ;;
        -r|--remove) flag=--complete-all-names ;;
        -*) return 0 ;;
        *)
            if [ "$COMP_CWORD" -eq 2 ]; then
                dir="$(command teleproj "${prev//\\/}" 2>/dev/null)"
                [ -d "$dir" ] || return 0
                while IFS= read -r name; do
                    printf -v quoted '%q' "$name/"
                    COMPREPLY+=("$quoted")
                done < <(cd -- "$dir" && compgen -d -- "$cur")
                compopt -o nospace 2>/dev/null
                return 0
            fi
            [ "$COMP_CWORD" -eq 1 ] || return 0
            case "$cur" in -*) return 0 ;; esac
            flag=--complete-names ;;
    esac
    while IFS= read -r name; do
        if [[ "${name,,}" == "${cur,,}"* ]]; then
            printf -v quoted '%q' "$name"
            COMPREPLY+=("$quoted")
        fi
    done < <(command teleproj "$flag" 2>/dev/null)
}
complete -F _teleproj_complete tp teleproj
"#;

/// Zsh completion for `tp` and `teleproj`: the first argument completes
/// project names (ignoring case), the second completes folders inside that
/// project, `--remove` completes names including missing projects, and
/// `--add` uses zsh's own file completion.
/// `compdef` only exists after `compinit`, so it is skipped when missing.
const ZSH_COMPLETION: &str = r#"_teleproj_complete() {
    local flag
    if [[ ${words[CURRENT-1]} == (-a|--add) ]]; then
        _files
        return
    elif [[ ${words[CURRENT-1]} == (-r|--remove) ]]; then
        flag=--complete-all-names
    elif (( CURRENT == 2 )) && [[ $PREFIX != -* ]]; then
        flag=--complete-names
    elif (( CURRENT == 3 )) && [[ ${words[2]} != -* ]]; then
        local dir
        dir="$(command teleproj ${(Q)words[2]} 2>/dev/null)"
        [[ -d $dir ]] && _path_files -W "$dir" -/
        return
    else
        return 1
    fi
    local -a names
    names=(${(f)"$(command teleproj $flag 2>/dev/null)"})
    compadd -M 'm:{a-zA-Z}={A-Za-z}' -a names
}
if (( $+functions[compdef] )); then
    compdef _teleproj_complete tp teleproj
fi
"#;

/// Shown when `teleproj init` is run without a shell.
pub fn missing_shell_message() -> String {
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

/// What `teleproj init <shell>` prints: the `tp` function and its completion.
pub fn init_script(shell: Shell) -> String {
    let completion = match shell {
        Shell::Bash => BASH_COMPLETION,
        Shell::Zsh => ZSH_COMPLETION,
    };
    format!("{}\n{}", POSIX_INIT, completion)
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

/// Whether teleproj is running inside the `tp` function, i.e. a jump will
/// really cd. Plain `teleproj <project>` (scripts, completion) only prints.
pub fn in_wrapper() -> bool {
    std::env::var_os(WRAPPER_ENV).is_some()
}

pub fn print_jump(path: &str) {
    println!("{}", jump_output(path, in_wrapper()));
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn missing_shell_message_lists_every_shell() {
        let message = missing_shell_message();
        assert!(message.contains("Supported shells: bash, zsh"));
    }

    #[test]
    fn init_script_includes_completion_for_tp_and_teleproj() {
        let bash = init_script(Shell::Bash);
        assert!(bash.starts_with(POSIX_INIT));
        assert!(bash.contains("--complete-names"));
        assert!(bash.contains("complete -F _teleproj_complete tp teleproj"));

        let zsh = init_script(Shell::Zsh);
        assert!(zsh.starts_with(POSIX_INIT));
        assert!(zsh.contains("--complete-names"));
        assert!(zsh.contains("compdef _teleproj_complete tp teleproj"));
    }

    #[test]
    fn init_script_completes_subfolders_inside_the_project() {
        let bash = init_script(Shell::Bash);
        assert!(bash.contains(r#"cd -- "$dir" && compgen -d -- "$cur""#));
        let zsh = init_script(Shell::Zsh);
        assert!(zsh.contains(r#"_path_files -W "$dir" -/"#));
    }

    #[test]
    fn init_script_completes_all_names_after_remove() {
        for shell in [Shell::Bash, Shell::Zsh] {
            let script = init_script(shell);
            assert!(script.contains("-r|--remove"));
            assert!(script.contains("--complete-all-names"));
        }
    }
}
