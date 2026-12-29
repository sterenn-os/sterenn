# Fuzz targets

Random input for the code that reads what another person or computer
wrote. Each target checks that reading never panics or hangs, and checks
what must hold whatever the input:

| Target | What it reads | Also checks |
| --- | --- | --- |
| `link_list` | A list of children from a linked computer | A list read here reads the same once written again |
| `link_messages` | A signed answer from a linked computer, and what a computer says of itself while linking | Ids, keys, names and accounts kept are well formed |
| `link_exchange` | Everything a linked computer sends in one exchange | Only its own list and answers that root would read are kept, under names that are ids |
| `link_answers` | An answer as root checks it, signed or not | One that passes is for this computer, from the one that signed it, of these days, and fit for the service's command line |
| `parental_files` | Rules, a child's requests, time used and given, the focus file | Rules, requests and time used are written back as read |
| `filter_log` | A child's filter log, the sites a parent types | A site belongs to its own base site |
| `download_links` | Links given to Downloads, the engine's list | |
| `browser_messages` | Everything a browser's extension sends to the downloads' engine | A line of the list has a web link or none, a browser's own download is a file of a folder, a line reads the same once written again |
| `video_answers` | What the video tool prints of a page: formats, a list, why it gave up | A list has only web links, a title gives a plain file name |
| `login_module` | The account and the way in that someone types at a login, and what the parental controls' check prints | A refusal always refuses, no name reads the rules of another account |

`.github/workflows/fuzz.yml` runs each target for a minute on pull
requests that change `build_files/first_steps`, and for a quarter of an
hour on Sundays. `seeds/` holds a few real inputs to start from. Sunday's run
also keeps the inputs that reached new code (the artifact `corpus-<target>`),
and the next runs start from them too.

## Running a target

```sh
cargo install --locked cargo-fuzz
cd tests/fuzz
cargo fuzz run --fuzz-dir . --sanitizer none --debug-assertions link_list seeds/link_list
```

The stable compiler is enough. Our code is safe Rust, so a target needs no
sanitizer. Sunday's run also tries each one for five minutes with the
address sanitizer, for the crates it calls. Stop with Ctrl+C.

## Replaying a failure

A failed run keeps the input as the artifact `fuzz-<target>`. Download it,
then:

```sh
cargo fuzz run --fuzz-dir . --sanitizer none --debug-assertions link_list path/to/crash-…
```

Once fixed, add the input to `seeds/<target>/` so that it is tried on
every run.
