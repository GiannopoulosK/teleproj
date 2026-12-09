# Teleproj

**Teleproj** is a lightweight Rust-based project jumper that lets you quickly switch (`cd`) into your saved project directories from anywhere.
It works by maintaining a simple config file (`~/.teleproj.toml`) with your project paths, and integrates into your shell with a wrapper function for seamless navigation.

---

## Features

* 🚀 Jump into projects by **index** or **name**
* 📂 Jump straight into a subfolder (`tp blog src/components`)
* ➕ Add new project paths (`--add`)
* 🏷️ Give projects custom names (`--add <PATH> --name <NAME>`)
* ➖ Remove projects by index or name (`--remove`)
* 🧹 Remove every project whose folder is gone (`--prune`)
* 📋 List all saved projects (`--list`)
* 🔍 Fuzzy matching for project names
* 📈 Picks the project you use most when a name matches several (frecency)
* ⇥ Tab completion of project names in bash and zsh

---

## Installation

1. Clone and build:

   ```sh
   git clone https://github.com/spmaris/teleproj.git
   cd teleproj
   cargo build --release
   ```

2. Move the binary into your `$HOME/.local/bin` (or anywhere in `$PATH`):

   ```sh
   mkdir -p ~/.local/bin
   ln -s "$(pwd)/target/release/teleproj" ~/.local/bin/teleproj
   ```

3. Add `~/.local/bin` to your `PATH` if not already there:

   ```sh
   echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
   source ~/.zshrc
   ```

---

## Shell Integration

A program can't change your shell's folder, so `tp` is a small shell function that runs
`teleproj` and `cd`s into the project it finds. Add one line to your shell config:

```sh
# ~/.zshrc
eval "$(teleproj init zsh)"

# ~/.bashrc
eval "$(teleproj init bash)"
```

Reload your shell:

```sh
source ~/.zshrc
```

Now you can use `tp` to jump into projects. Run `teleproj init zsh` on its own to see the
function it adds.

`tp` only `cd`s on an actual jump. Every other output (`--list`, errors, messages) is printed
as is. Running `teleproj <project>` directly still just prints the path, for use in scripts.

If you copied the older `tp()` function into your config by hand, replace it with the line above.

### Tab completion

The same line also sets up tab completion for `tp` and `teleproj`:

```sh
tp bl<TAB>        # → tp blog-app
tp <TAB>          # lists every project name
tp blog-app s<TAB>    # → tp blog-app src/ (folders inside the project)
tp --add ~/Pro<TAB>   # normal file/folder completion
tp --remove ol<TAB>   # → tp --remove old-site (missing projects too)
```

Completion offers each project's custom name and folder name, ignoring case. Projects
whose folder no longer exists are left out, except after `--remove`. In zsh, put the `eval` line **after**
`compinit` (most frameworks such as oh-my-zsh run it for you); otherwise only the `tp`
function is set up. If you set up `tp` before completion existed, open a new shell to
pick it up.

---

## Usage

```sh
Usage: teleproj [OPTIONS] [PROJECT] [SUBFOLDER] [COMMAND]

Commands:
  init  Print the shell function that makes `tp` cd into projects. Add `eval "$(teleproj init zsh)"` to your shell config

Arguments:
  [PROJECT]    Jump to a project by index or name
  [SUBFOLDER]  Jump to this folder inside the project instead, e.g. src/components

Options:
  -a, --add <PATH>           Add a new project path
  -n, --name <NAME>          Give the project a custom name (use with --add)
  -r, --remove <INDEX|NAME>  Remove a project by index or exact name
  -l, --list                 List saved projects
      --prune                Remove every project whose folder no longer exists (asks first)
  -h, --help                 Print help
  -V, --version              Print version
```

### Examples

Add a project:

```sh
teleproj --add ~/Projects/blog-app
teleproj --add ~/Projects/todo-cli
teleproj --add ~/Projects/game-engine
```

Give a project a custom name (useful when two folders share a name):

```sh
teleproj --add ~/Work/blog-app --name work-blog
```

Running `--add` with `--name` on a path that is already saved just sets its name.
Names are case-insensitive, must be unique and cannot be plain numbers (those are indices) or `init`.

List saved projects:

```sh
tp --list
# Saved projects:
# 0: blog-app (/home/user/Projects/blog-app)
# 1: todo-cli (/home/user/Projects/todo-cli)
# 2: game-engine (/home/user/Projects/game-engine)
```

Jump by index:

```sh
tp 1
# → cd into ~/Projects/todo-cli
```

Jump by name:

```sh
tp blog
# → cd into ~/Projects/blog-app

tp work-blog
# → cd into ~/Work/blog-app (an exact custom name always wins)
```

Fuzzy matching looks at both the custom name and the folder name. When a name matches
several projects, the best match wins (exact, then prefix, then contains, then fuzzy), and
among equally good matches the one you jump to most often and most recently wins:

```sh
tp api
# → cd into ~/Projects/api-client if that's the api-* project you use most
```

Only jumps through `tp` count as visits; running `teleproj <project>` in a script doesn't.
If the top matches are equally good and equally used, teleproj lists them and asks for an
index instead.

Jump into a folder inside a project:

```sh
tp blog src/components
# → cd into ~/Projects/blog-app/src/components
```

The subfolder must exist inside the project; tab completion lists the project's folders.

Remove a project by index or name:

```sh
teleproj --remove 2
teleproj --remove work-blog
```

Removing never uses fuzzy matching: the name must be a project's exact custom name or
folder name (ignoring case). If several projects share a folder name, teleproj lists them
and asks for the index instead.

Projects whose folder no longer exists stay in the list, marked `[missing]`, so the
numbers shown by `--list` are always the ones `--remove` and `tp <index>` use.

Remove all of them at once with `--prune`. It lists the missing projects and asks before
removing anything, in case a folder is only missing because a drive isn't mounted:

```sh
teleproj --prune
# These projects' folders no longer exist:
#   3: old-site (/home/user/Projects/old-site) [missing]
# Remove 1 project(s)? [y/N]
```

Indices after the removed projects move up, so check `--list` again afterwards.

---

## Config File

Projects are stored in:

```
~/.teleproj.toml
```

Example:

```toml
[[projects]]
path = "/home/user/Projects/blog-app"

[[projects]]
path = "/home/user/Projects/todo-cli"

[[projects]]
path = "/home/user/Work/blog-app"
name = "work-blog"
visits = 12
last_visit = 1796821394
```

`visits` and `last_visit` (seconds since 1970) are written by `tp` to rank matches;
projects you've never jumped to don't have them. The file is written atomically, so an
interrupted save can't corrupt it, and a symlinked config stays a symlink.

Older config files that use `paths = [...]` are still read, and are converted to
this format the next time teleproj saves the config.

---
    

## License

Teleproj is licensed under the MIT License. See `LICENSE` for details.

