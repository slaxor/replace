# subvert

`subvert` replaces text in files, recursively and in place. With `-s` it
replaces every naming style of a name in its own, like `:Subvert` from
Tim Pope's [vim-abolish](https://github.com/tpope/vim-abolish).

```console
$ subvert -s -n FooBar BarFoo
./main.go
3- const env = "FOO_BAR=1 foo-bar --foo-bar=2"
3+ const env = "BAR_FOO=1 bar-foo --bar-foo=2"
4- type FooBar struct{ fooBar int }
4+ type BarFoo struct{ barFoo int }
dry run: 5 replacements in 1 file
```

## Install

```sh
nix profile install github:slaxor/subvert       # subvert, with man page
nix profile install github:slaxor/subvert#gui   # subvert-gui, on Linux
cargo install subvert-cli                       # subvert
cargo install subvert-gui                       # subvert-gui
```

On NixOS, `cargo install subvert-gui` builds a program that does not find
Wayland's and X11's libraries when it starts; the flake's does.

The [releases](https://github.com/slaxor/subvert/releases) have

- `subvert` as a static binary for Linux on x86_64 and aarch64, and for
  Windows; the aarch64 one is for Termux on Android too
- `subvert-gui` for Linux as .deb, .rpm and Arch packages and as archives,
  and for Windows as an installer and an archive

## Usage

`subvert [OPTIONS] OLD NEW [PATHS]...`, where PATHS defaults to the current
directory and `-` filters standard input, as in `:%!subvert -s foo bar -`.

| Option                    | Effect                                          |
| ------------------------- | ----------------------------------------------- |
| `-s`, `--subvert`         | every naming style, each replaced in its own    |
| `-i`, `--ignore-case`     | ignore case                                     |
| `-S`, `--smart-case`      | ignore case unless OLD contains a capital       |
| `-w`, `--whole-words`     | not inside longer words, see below              |
| `-E`, `--regex`           | OLD is a regular expression, see below          |
| `-m`, `--rename`          | names of files and directories too              |
| `-c`, `--confirm`         | ask before each change                          |
| `-n`, `--dry-run`         | show the changes without making them            |
| `-t`, `--tui`             | look at everything full screen first, see below |
| `-g`, `--gitignore`       | leave out what git ignores                      |
| `-x`, `--exclude PATTERN` | leave out files, in `.gitignore` syntax         |
| `-X`, `--exclude-from FILE` | read such patterns from a file                |
| `-e`, `--except TEXT`     | leave this text alone, exactly as given         |

`-x`, `-X` and `-e` can be given several times. `subvert --help` has examples.

### Whole words

With `-w`, OLD has to be a whole word, as with `grep -w`. With `-s` as well,
the words that a name consists of count too, like the `v` flag of
vim-abolish:

| Text                           | `-w cat dog`                   | `-sw cat dog`                  |
| ------------------------------ | ------------------------------ | ------------------------------ |
| `cat cats concatenate`         | `dog cats concatenate`         | `dog cats concatenate`         |
| `cat-flap my_cat myCat CAT_ID` | `dog-flap my_cat myCat CAT_ID` | `dog-flap my_dog myDog DOG_ID` |

For a word in any style that is not part of a name with `_` or a capital,
use a regular expression: `subvert -Es '\<cat\>' dog` leaves `my_cat` and
`myCat` alone.

### Regular expressions

With `-E`, OLD is a regular expression and `\1` in NEW is what its first
group matched:

```sh
subvert -E '(\w+)@(\w+)' '\2: \1'        # root@kea to kea: root
subvert -E '\b(\w+) \1\b' '\1'          # the the to the
subvert -Em '^img_(\d+)' 'photo-\1'      # rename img_01.jpg to photo-01.jpg
subvert -E '[ \t]+$' ''                  # no spaces at the ends of lines
```

- NEW: `\1` to `\9` are the groups, `\0` is the whole match, `\n` a
  newline, `\t` a tab and `\\` a backslash.
- OLD: the syntax is that of
  [fancy-regex](https://docs.rs/fancy-regex/latest/fancy_regex/#syntax),
  with `\1` for a group that repeats and look-around such as `foo(?!bar)`.
  `^` and `$` are the ends of a line, or of a name with `-m`. `.` stops at
  the end of a line, but `\s` and `[^a]` do not:
  `\s+$` takes blank lines with it, `[ \t]+$` does not.
- `-i` and `-S` work as usual.
- With `-s`, a `_`, `-` or space in OLD stands for the step to the next
  word in any style, and NEW, without groups, takes on the style found:
  `subvert -Es 'get_(user|group)' load_all` turns `getUser` into `loadAll` and
  `GET_GROUP` into `LOAD_ALL`.

### Naming styles

`-s` knows words joined by `_`, `-`, a space or nothing, in `lower`,
`UPPER`, `Title`, `camel` and `Sentence` case. OLD as typed always
becomes NEW as typed.

A single word does not show its style, so `subvert` looks at what is around
it. With `subvert -s foo bar_baz`:

| Before       | After            |
| ------------ | ---------------- |
| `foo`        | `bar_baz`        |
| `foo-client` | `bar-baz-client` |
| `fooClient`  | `barBazClient`   |
| `Foo`        | `BarBaz`         |
| `FOO`        | `BAR_BAZ`        |

That only changes the separator of a NEW typed in the same case as OLD.
With `subvert -s foo HTTPServer`, `foo-client` becomes `HTTPServer-client`.

Matches inside longer words count: `cat` is found in `concatenate`,
unless you pass `-e concatenate`.

### What it leaves alone

- `.git`, `.hg`, `.svn`, `.bzr`, `.jj`
- the content of binary files, which are those with a NUL byte
- read-only files, which are reported
- existing files that a rename would overwrite, which are reported
- the targets of symbolic links: links are neither followed nor
  adjusted when `-m` renames what they point to

Other hidden files are included.

On Windows, patterns for `-x` are written with `/` as well, and names
that differ only in case are the same file.

The exit status is 0 if everything went well, even without a match, 1
if some file failed and 2 for wrong arguments.

### Input from outside

`subvert` never runs commands, and a new name cannot leave its folder. When a
script passes on what somebody else typed:

```sh
subvert --exclude="${pattern}" -- "${old}" "${new}" "${folder}"
timeout 10 subvert -E -- "${old}" "${new}" "${folder}"
```

- `--` keeps OLD and NEW from being read as options.
- With `-E`, some regular expressions take practically forever on some
  texts. Without it, there is no such OLD.
- While `subvert` runs, nobody you do not trust should be able to change the
  folder: they could swap a file for a link to one outside.

## Full screen
![
  The tui appearance in nvim of a folder, whith the matches and 
  replacements, the files it would change and the lines in the preview
](assets/subvert-tui-in-nvim.png)

`subvert --tui [OLD] [NEW] [FOLDER]` shows a form with what the command line
says filled in, every file and folder that would change, and the lines of
the selected one before and after:

```text
Folder    /home/me/src/project
Old       SubvertGui                     New       FancyWindow
Leave out vendor/                        Keep
Options   [x] s All naming styles  [ ] i Any case  [ ] S Smart case  [ ] E Regex
          [ ] w Whole words  [x] m Rename files too  [ ] g Skip what git ignores
────────────────────────────────────────────────────────────────────────────────
cmd/subvert-gui → fancy-window │/home/me/src/project/cmd/subvert-gui/main.go
cmd/subvert-gui/main.go       5│    3 - const env = "SUBVERT_GUI=1 subvert-gui"
                               │    3 + const env = "FANCY_WINDOW=1 fancy-window"
```

| Key                          | Effect                                     |
| ---------------------------- | ------------------------------------------ |
| Tab, Shift-Tab               | next and previous field, or the options    |
| the letter shown, in Options | switches that option on or off             |
| Up, Down                     | select a file, or in Folder a folder       |
| Page Up, Page Down           | scroll the preview                         |
| Shift-Left, Shift-Right      | scroll it sideways                         |
| Enter                        | replace, after a `y`; goes to a new Folder |
| Ctrl-R                       | look again                                 |
| Esc, Ctrl-C                  | quit                                       |

### Another folder

While Folder has the focus, the list shows folders instead of files. Pick one
with Up and Down, or type parts of its path as in fzf: `tui` or `cl/tu` finds
`cli/src/tui`. Enter goes there, and Tab goes on to the next field as well.
Backspace after the current folder goes one up, and Ctrl-U makes room for a
path from the start.

What git ignores is not among them, and hidden folders only are if you type
the dot. Every other folder works too if you type its path in full.

A file that changed since it was shown is left alone and reported. `-X`,
`-c` and `-n` do not go with `--tui`. Patterns with a slash start from the
current directory as usual, or from Folder if that is somewhere else.

## With a window

`subvert-gui [folder]` does the same with a preview, on Linux and Windows:

![The gui version](assets/subvert-gui.png)
- As long as Old is empty the list shows the folder: click through it. While
  you are in Folder it shows folders to pick from in any case, and typing
  parts of a path works as described above.
- Type something under Old and the list shows every file and folder that
  would change, with the number of replacements and the new name.
- Click one to see its full path, and its lines before and after. In the
  list, long paths lose their middle.
- Replace asks once more, then does what the preview showed. A file that
  changed in the meantime is left alone and reported.

Leave out and Keep are `-x` and `-e` and take several entries with
commas between them; a comma in an entry is `\,` and a backslash `\\`.
Tab goes through the fields, Up and Down through the list, Page Up and
Down through the preview; Ctrl-V pastes, Ctrl-R looks again, F1 tells
the version.

It is built on [wimp](https://github.com/slaxor/wimp).

## Library

Everything `subvert` does is in the crate `subvert`, for programs of your own:

```sh
cargo add subvert
```

A `Replacer` finds edits, `apply` makes them:

```rust
use subvert::{Matching, Replacer, apply};

fn main() -> std::io::Result<()> {
    let replacer = Replacer::new("foo_bar", "new_name", Matching::Subvert, &[])?;
    let text = b"let fooBar = FOO_BAR;";
    let edits = replacer.edits(text)?;
    assert_eq!(edits.len(), 2);
    assert_eq!(apply(text, &edits), b"let newName = NEW_NAME;");
    Ok(())
}
```

The same for all files in a folder, without what git ignores:

```rust,no_run
use subvert::walk::{Filter, walk};
use subvert::{Matching, Replacer, apply, files};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let replacer = Replacer::with_regex(r"(\w+)@(\w+)", r"\2: \1", Matching::Exact, &[])?;
    let filter = Filter { gitignore: true, ..Filter::default() };
    for entry in walk(&["src".into()], &filter)? {
        let entry = entry?;
        if entry.is_file && let Some(text) = files::read_text(&entry.path)? {
            let edits = replacer.edits(&text)?;
            if !edits.is_empty() {
                files::write(&entry.path, &apply(&text, &edits))?;
            }
        }
    }
    Ok(())
}
```

| `subvert`        | Library                                               |
| ---------------- | ----------------------------------------------------- |
| `-s`, `-i`, `-S` | `Matching`                                            |
| `-w`             | `Replacer::whole_words`                               |
| `-E`             | `Replacer::with_regex`                                |
| `-e`             | the last argument of `Replacer::new` and `with_regex` |
| `-g`, `-x`, `-X` | `walk::Filter`                                        |
| `-m`             | `Replacer::new_path`, `files::rename`                 |
| `-n`             | `preview::changes`, `files::Rehearsal`                |
| `-c`             | leave out of the edits what you do not want           |

[`text.rs`](https://github.com/slaxor/subvert/blob/master/lib/examples/text.rs) and
[`folder.rs`](https://github.com/slaxor/subvert/blob/master/lib/examples/folder.rs)
are complete programs. The second one does what `subvert -sgm -x '*.lock'`
does, but only shows it unless you add `--write`:

```sh
cargo run -p subvert --example text
cargo run -p subvert --example folder -- OLD NEW FOLDER
```

`just doc` opens the documentation. The library is GPLv3 like the rest,
and so has to be a program that you distribute with it.

`review/` is not meant for others: it is what `subvert --tui` and `subvert-gui`
share, the form, the search in the background and the preview.

## Development

`nix develop`, then `just ci` checks what CI checks, `just run` and `just
gui` start the two programs.

| Recipe                       | What for                                              |
| ---------------------------- | ----------------------------------------------------- |
| `just torture`               | what is too slow or too mean for `just ci`, see below |
| `just bench [NAME]`          | how fast it is, and what changed since the last run   |
| `just profile [NAME] [SECS]` | flame graphs, in `target/criterion/*/*/profile/`      |

NAME is a benchmark such as `find` or `find/regex`. To compare two
versions, run `just bench` on the first, then on the second.

`just torture` is for now and then; CI does not run it. It tries random
texts and trees, 100,000 files, `kill -9`, a full disk and hopeless
regular expressions, and the
[big list of naughty strings](https://github.com/slaxor/big-list-of-naughty-strings)
as text, patterns, file names and input in both front ends, except for
the sections about browsers, databases and other things subvert does not have.

`just release 2.1.0` sets the version, tags it and pushes both to
`origin`. CI on Gitea builds the archives and puts them on the release
there, and on GitHub's too if these are set under Actions:

- variable `MIRROR`: the repository on GitHub, `slaxor/subvert`
- secret `MIRROR_TOKEN`: a fine-grained GitHub token that may read and
  write its Contents

`just wimp` moves to the newest wimp, which has the release scripts too.
The tag goes to GitHub with the release; `master` there is pushed by hand.

After the push, `just release` sends the crates to crates.io. That takes a
`cargo login` once. If only that step failed, `just publish` repeats it.

## License

GPLv3, see [LICENSE](https://github.com/slaxor/subvert/blob/master/LICENSE). `subvert-gui` contains the Spleen font,
see [LICENSE.spleen](https://github.com/slaxor/subvert/blob/master/LICENSE.spleen).
