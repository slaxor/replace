# replace

`sv` replaces text in files, recursively and in place. With `-s` it
replaces every naming style of a name in its own, like `:Subvert` from
Tim Pope's [vim-abolish](https://github.com/tpope/vim-abolish).

```console
$ sv -s -n FooBar BarFoo
./main.go
3- const env = "FOO_BAR=1 foo-bar --foo-bar=2"
3+ const env = "BAR_FOO=1 bar-foo --bar-foo=2"
4- type FooBar struct{ fooBar int }
4+ type BarFoo struct{ barFoo int }
dry run: 5 replacements in 1 file
```

## Install

```sh
nix profile install github:slaxor/replace       # sv, with man page
nix profile install github:slaxor/replace#gui   # sv-gui, on Linux
cargo install --git https://github.com/slaxor/replace replace-cli
```

The [releases](https://github.com/slaxor/replace/releases) have static
binaries for Linux on x86_64 and aarch64.

## Usage

`sv [OPTIONS] OLD NEW [PATHS]...`, where PATHS defaults to the current
directory and `-` filters standard input, as in `:%!sv -s foo bar -`.

| Option                    | Effect                                          |
| ------------------------- | ----------------------------------------------- |
| `-s`, `--subvert`         | every naming style, each replaced in its own    |
| `-i`, `--ignore-case`     | ignore case                                     |
| `-S`, `--smart-case`      | ignore case unless OLD contains a capital       |
| `-m`, `--rename`          | names of files and directories too              |
| `-c`, `--confirm`         | ask before each change                          |
| `-n`, `--dry-run`         | show the changes without making them            |
| `-g`, `--gitignore`       | leave out what git ignores                      |
| `-x`, `--exclude PATTERN` | leave out files, in `.gitignore` syntax         |
| `-X`, `--exclude-from FILE` | read such patterns from a file                |
| `-e`, `--except TEXT`     | leave this text alone, exactly as given         |

`-x`, `-X` and `-e` can be given several times. `sv --help` has examples.

### Naming styles

`-s` knows words joined by `_`, `-`, a space or nothing, in `lower`,
`UPPER`, `Title`, `camel` and `Sentence` case. OLD as typed always
becomes NEW as typed.

A single word does not show its style, so `sv` looks at what is around
it. With `sv -s foo bar_baz`:

| Before       | After            |
| ------------ | ---------------- |
| `foo`        | `bar_baz`        |
| `foo-client` | `bar-baz-client` |
| `fooClient`  | `barBazClient`   |
| `Foo`        | `BarBaz`         |
| `FOO`        | `BAR_BAZ`        |

That only changes the separator of a NEW typed in the same case as OLD.
With `sv -s foo HTTPServer`, `foo-client` becomes `HTTPServer-client`.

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

The exit status is 0 if everything went well, even without a match, 1
if some file failed and 2 for wrong arguments.

## With a window

`sv-gui [folder]` does the same with a preview, natively on Linux:

![A folder, what to replace, the files it would change and the lines in
one of them](assets/sv-gui.png)

- As long as Old is empty the list shows the folder: click through it, or
  type a path under Folder and press Return.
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

`lib/` is the crate `replace`; `just doc` opens its documentation.

## Development

`nix develop`, then `just ci` checks what CI checks, `just run` and `just
gui` start the two programs.

`just release 2.1.0` sets the version, tags it and pushes both to
`origin`. CI on Gitea builds the archives and puts them on the release
there, and on GitHub's too if these are set under Actions:

- variable `MIRROR`: the repository on GitHub, `slaxor/replace`
- secret `MIRROR_TOKEN`: a fine-grained GitHub token that may read and
  write its Contents

`just wimp` moves to the newest wimp, which has the release scripts too.
The tag goes to GitHub with the release; `master` there is pushed by hand.

## License

GPLv3, see [LICENSE](./LICENSE). `sv-gui` contains the Spleen font,
see [LICENSE.spleen](./LICENSE.spleen).
