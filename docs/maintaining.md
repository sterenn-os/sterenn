# Maintaining Sterenn OS

The steps that keep Sterenn OS going: what runs on its own, what needs a
person, and what to do when something breaks. For changes and translations,
see [CONTRIBUTING.md](../CONTRIBUTING.md), for how the repository is put
together, [architecture.md](architecture.md).

## What runs on its own

GitHub starts a scheduled run late, often by 5 to 11 hours: these are the
earliest times.

| When (UTC) | Workflow | What it does |
| --- | --- | --- |
| Every day, 05:11 | `check-cosmic-version.yml` | Compares Fedora and COSMIC with the image, opens an update pull request when one moved |
| Every day, 06:17 | `build.yml` | Builds both images with Fedora's updates and publishes them to `testing` (skipped if `testing` was built in the last hours) |
| Each merge to `main` | `build.yml` | Builds, boot-tests and publishes to `dev`. The boot test is the short one, up to a session: the full one passed on the pull request, and runs again on the daily build |
| Each merge to `main`, and every day at 00:07 | `helpers-cache.yml` | Builds and attests the helper stages (patched COSMIC programs, the tour and Tools) that `main`'s cache lacks (`build-helpers.yml`), so that pull requests and `main`'s builds find them instead of building them |
| Every day, 09:47 | `fedora-fixes.yml` | Lists the security fixes, Fedora's and those of the crates in our programs, that `stable` and `testing` lack, in both editions, and keeps the "Security fixes waiting for stable" issue open while one needs a person (below). Then compares the last build of each image and package repository we build from, and the kernel of `stable` and `testing` with Fedora's, against the days they may take, and keeps the "Upstreams that stopped moving" issue open while one is late ("An upstream that stopped") |
| Mondays, 02:41 | `test-journeys.yml` | Uses the published `testing` as a family does, in a virtual machine: it reads the screen, clicks and types, from the first login to a child's day, in every language of the apps (in English and in French on pull requests that change the test, on `dev`) |
| Mondays, 04:41 | `check-app-sources.yml` | Checks that the apps the image installs on request and those our programs offer still exist on Flathub and Homebrew, that those for children are rated for them, that the first-boot ones reach no more of the computer than `tests/app-permissions.txt` says, and that the AI models to pick are on Docker Hub, looks for published vulnerabilities in the crates and npm packages ("Rust and npm advisories"), checks the workflows ("Workflow security", zizmor), that the files copied from other projects are still the same there ("Copied files"), and that `stable` is at most 15 days old and the NVIDIA edition still about 2 GB more to download |
| Tuesdays, 12:23 | `promote-stable.yml` | Moves `stable` to the daily build from 3 days before that Tuesday (however late GitHub starts the run), once its update tests, journeys and live ISOs pass, then publishes those ISOs |
| Wednesdays, 05:23 | `check-cosmic-patches.yml` | Tries every change that we make to COSMIC's programs on the main branch of their code, which the next release comes from, and keeps the "COSMIC patches to adapt before its next release" issue open while one no longer applies. Tests the keys and passwords of the patched login and lock screens on Fedora's code (`tests/greeter`, also on pull requests that change them) |
| Wednesdays, 05:13 | `check-site.yml` | Looks at the website and the downloads as they are online (`tests/check-live-site.py`): certificates, pages, search, browser extensions, the live ISOs against their signed checksum, links to other sites. Then at `stable` from outside, its signatures, provenance and versions, and at what others say of the project (OpenSSF, the domain's registration and mail records, internet.nl) against the last values (`tests/published-state.json`) |
| Thursdays, 03:23 | `test-system.yml` | Installs the published `testing` in virtual machines, one for each part of `tests/system`, for what the boot test has no time for: what each account may do and the web filter, a power cut, a full disk and a clock that jumps, what the computer contacts beside what the Privacy page tells, the apps opened by turns, two linked computers, other hardware, the end of a child's day, another version and back, the installer of the published ISO, the start of each window and the panel on each wallpaper. In the first week of the month, the settings that Fedora's security guide checks (OpenSCAP) as well. While its issue is open, the apps and the settings of the week when it opened run again, until they pass |
| Fridays, 03:53 | `check-details.yml` | The spelling of the apps, the site and the guide in every language (on pull requests that change them too), secrets in the repository's history, and the protections of our programs in `testing` |
| After each promotion | `release-notes.yml`, `pages.yml` | Release notes and README versions, website (text and screenshots), all from the new `stable` |
| 1st of the month | `clean-images.yml` | Lists the image versions older than 90 days (deletes only when run by hand with "delete") |
| Each merge to `main`, and Saturdays at 07:29 | `scorecard.yml` | Rates the repository's supply chain practices with OpenSSF Scorecard: results in the Security tab and on the README badge |
| Each merge to `main`, and each issue, comment, review, discussion or release that a maintainer writes | `personal-info.yml` | Looks for personal information in what is public ("Personal information", below). Its issue is closed by hand |
| Saturdays, 00:43 | `check-next-fedora.yml` | Once Fedora publishes the base image of the release after ours, builds the image on it and starts it in a virtual machine, and keeps the "What the next Fedora breaks" issue open while something does not work yet. Publishes nothing |
| Saturdays, 04:53 | `devcontainer.yml` | Creates the development container (`.devcontainer/`) with Docker and with rootless Podman, and runs in it the lint, the website's build, the apps' tests, a fuzz target and the coverage measure (also on pull requests that change the container) |
| Sundays, 02:23 | `test-measures.yml` | Measures the unit tests of the apps' crate: the lines they run and the small changes they notice (`tests/coverage.py`, `tests/mutants.py`), and those that the tests of the scripts run as root notice (`tests/shell-mutants.py`). Fails under a floor. The tests that press everything in the windows go further than in the image build, and go through them with the keyboard alone, with double clicks, on a slow computer, on one where nothing works, in a narrow window, going on before an answer came, and leaving in the middle of what is under way (`people_check.rs`, whose counts are in the run's log). The scripts run as root also start twice at once, and the screen time goes through thousands of random days |
| Sundays, 03:37 | `fuzz.yml` | Fuzzes the code that reads what another person or computer wrote (`tests/fuzz`), a quarter of an hour per target, then five minutes with the address sanitizer. A minute each on pull requests that change the apps' sources |
| Weekly | Renovate | Pull requests for base images, Homebrew's image and Actions. Non-major ones merge themselves when green |
| After each `testing` build, and by hand | `test-update.yml` | The update test of a promotion, from `stable` to the new `testing`, or by hand between any two published images (it also runs on pull requests that change the test: from `stable` to `testing`, or from the stable before when they are the same image, with the pull request's `sterenn-start-watch`, `sterenn-updates-helper` and `sterenn-bootc` in place of theirs). By hand, `returns` repeats the return to the earlier version, for a fault that does not show each time |
| By hand | `share-screenshots.yml` | Copies the screenshots of a build, and of a run of `test-update.yml` or `test-journeys.yml`, to the `screenshots` branch, to look at them without downloading the build's artifacts. With them, what the image holds (`tests/image-facts.sh`): the text of the files that come from Homebrew's image, every program and setting with its rights, the units, the packages |

A failed scheduled run opens a **"CI failure: …" issue**, assigned to the
maintainers of [GOVERNANCE.md](../GOVERNANCE.md) so that GitHub writes to
them. That issue is the signal to look: nothing else needs watching. It
closes when a later run passes (for `build.yml`, a `testing` build: a merge
has the short boot test). A run of another branch, started by hand, opens and
closes none.

Once the fix is merged, start that workflow by hand on `main` with its form as
it is, rather than wait for its hour: the run closes the issue, or shows the
next fault the same day. `test-journeys.yml` and `test-system.yml` look at
`testing`, with the tests of its commit: run `build.yml` first. Three do not go
this way. `scorecard.yml` runs at the next merge, `pages.yml` puts `stable`'s
website online ("A website fix sooner"), and `promote-stable.yml` moves
`stable`. A promotion that failed after `stable` moved only runs again a week
later: once repaired by hand, close its issue.

Two badges of the README follow the project's practices:

- **OpenSSF Scorecard** goes down when a check of `scorecard.yml` finds
  something new. The lint runs the checks that read the repository's files on
  each pull request (workflow rights, pinned actions and images, committed
  programs, security policy, license), and one that loses a point
  fails. For the others, the Security tab ("Code scanning") names each point
  with its file and line. Fix it there, or dismiss the alert with its reason
  when the point does not apply. The checks about people (reviews, contributors) stay
  low while one person maintains the project. "Vulnerabilities" also counts
  notices that are no known flaw, such as a crate no longer maintained: the
  ones we looked at are in `osv-scanner.toml`, beside the `Cargo.lock` of the
  apps, with their reason.
- **OpenSSF Best Practices** holds the maintainers' own answers, on
  [bestpractices.dev](https://www.bestpractices.dev/projects/18523). When a
  change makes one wrong (a new test, a signing key, a security rule),
  a maintainer edits that answer in the week, with the link to the change.

## The weekly stable promotion

`stable` moves on its own on Tuesdays, both images together and to the
same version: the build of the Saturday before, or the last one before it when
that day has none (`SOAK_DAYS`). The wait checks nothing. It leaves time for a
fault of Fedora or COSMIC to be reported, and for the review below.

Before `stable` moves, for each image:

- An update test installs the current `stable` in a virtual machine (before
  the first stable release, the testing build before the new one), lets its
  automatic update (uupd) download the new image, reboots, checks the
  desktop and the EFI system partition and, for `sterenn`, rolls back. A
  family's accounts, settings, files and backup must still be there
  (`tests/vm-family.sh`), and three children's parental rules (web filter,
  apps validated by a parent, screen time, bedtime) must still apply after the
  update and after going back.
- Its live ISO is built from the new image, installed in a virtual machine
  with the installer and started.

A family's journeys (`journeys.yml`) also run on `sterenn`, in English and in
French: a first login, a child's account and its day, a backup and so on, by
reading the screen, clicking and typing.

The two ISOs must also fit in the free storage of the downloads (10 GB).

If any of these fails, `stable` stays where it is and an issue opens. The
run summary lists what was checked. Once `stable` has moved, the ISOs that
passed go online, then the release notes and the website follow.

- **Before a promotion**, merge or hold the pull requests in progress: the
  website and README screenshots are taken from the new `stable`, so they
  show whatever it contains.
- **A review before each promotion**: someone who did not write the changes,
  a person or a coding assistant started afresh, reads everything merged
  since the last commit reviewed. What runs as root, the children's rules,
  the updates and the publishing are also tried, not only read. A flaw that
  can lose files, get around a child's rules or give rights to someone who
  should not have them is fixed first. Note the commit reviewed: the next
  review starts there. For the weekly promotion, do it between the
  Saturday build and Tuesday, and freeze `stable` (below) if it must wait.
- **The website follows `stable`**, as the live ISOs do: `pages.yml` builds
  it from the commit `stable` was built from and deploys it only after a
  promotion. A website change merged to `main` therefore goes online with
  the `stable` that contains it. Running `pages.yml` by hand deploys
  `stable`'s commit again.
- **A website fix sooner**, without a promotion: make a branch from
  `stable`'s commit (its `org.opencontainers.image.revision` label) and
  cherry-pick the merged website commits onto it, then run `pages.yml` by
  hand with that branch as `ref`. The workflow refuses a branch that does
  not contain `stable`'s commit or changes anything outside `website/`, so
  a fix that needs a new screenshot waits for the promotion.
- **The website's address** is `https://sterenn-os.org/`, the custom domain
  set in the repository's Pages settings (no CNAME file: the site is
  deployed by a workflow). The domain's DNS is on Cloudflare, with the
  GitHub Pages records set to "DNS only". The old
  `sterenn-os.github.io/sterenn/` address redirects to it.
- **Search engines**: Google Search Console and Bing Webmaster Tools say
  which pages are indexed, in which language, and why others are not. The
  domain is a "Domain" property in Search Console, verified by a TXT record
  in its Cloudflare DNS, and Bing Webmaster Tools imports it from there.
  Each page names its versions in the other languages (hreflang). The
  sitemap, named in `robots.txt`, dates each page by the last change of its
  text, compared with the site online (`website/sitemap.py`).
- **Sensitive code spends 7 days in `testing`** once Sterenn OS is
  announced publicly and other people use `testing`: a change to code that
  runs as root, talks to the network or applies children's rules reaches
  `stable` only after a week in `testing`. Set `SOAK_DAYS` to 7 in
  `promote-stable.yml` at that time, and correct the pages that give the
  delay. A promotion sooner does not skip it: promote an older build without
  the change, or wait.
- **To promote sooner** (a fix users need now): run `build.yml` by hand on
  `main`, wait for it, then run `promote-stable.yml` by hand with
  `source_tag` left empty: it takes the newest `testing` build.
- **A security fix sooner**: the "Security fixes waiting for stable"
  issue names each fix that needs a person, and why. When `testing` already
  has a critical or important one, run `promote-stable.yml` by hand with
  `source_tag` left empty, tests included: it takes the newest `testing`
  build, the one the issue names ("Last checked") or a later one. If a
  change in that build still needs its 7 days in `testing` (above), wait
  for them instead. When `testing` lacks a fix for days, look at the daily
  build (a failed run, or a base image that lags) and, for the kernel of
  `sterenn-nvidia`, at NVIDIA's modules ("An upstream that stopped"). When
  `stable` has lacked one for 12 days, the weekly promotion missed it: look at
  the last one. The issue gives the day by which `stable` needs each fix, 15
  days after it came out: promote sooner if the weekly promotion comes after
  that day. For a crate of our programs, which SECURITY.md promises that day
  for, update it first (see "A vulnerable crate"). The issue closes on its own
  once no fix needs a person.
- **When `stable` moved for one image alone** (the run says that it "differs
  between the images"): start that run's failed jobs again. They stop when
  another promotion ended since. Run the workflow by hand then, with the
  version of the image that is ahead as `source_tag`, or after a recall the one
  that it went back to: the other image follows. The weekly run takes neither
  back: it waits for a build newer than both.
- **To freeze `stable`**: disable `promote-stable.yml` in the Actions tab
  until the problem is fixed.

Tags are copied by digest, so the signature made by the build stays valid.
A second promotion on the same day replaces that day's `stable-YYYYMMDD` tag
and release. The version it replaces keeps its own tag (`45.YYYYMMDD.N`).

### Recall a stable

When a `stable` turns out bad, point it back to a good version:

1. Choose the last good `stable` on the releases page, by the version in its
   title, without the F (`45.20261220`). A date alone (`20261220`) is the
   testing build of that day, which can be another image. Computers refuse
   to go back more than 30 days (`sterenn-bootc`).
2. Run `promote-stable.yml` by hand with that tag as `source_tag`, and
   "skip tests" ticked if it is urgent. In a few minutes, `stable` and the
   dated tags of the bad version hold the good one, so Control Center no
   longer offers it. Computers take the good version with their next daily
   update. One that had only downloaded the bad version drops it at that
   check, unless it restarts first.
3. The same run marks the bad version's release as recalled and opens an
   issue. **The weekly promotion waits while that issue is open**: it would
   bring the same fault back.
4. The website offers the bad ISOs until `build-live-iso.yml`, which the run
   starts, has replaced them (about an hour and a half). When the fault is
   in the installer itself, delete both `.iso` files first, on Cloudflare's
   dashboard (R2, the bucket that `R2_BUCKET` names): the download fails
   instead.
5. Merge the fix. Then either promote it by hand once it is in `testing`
   (`source_tag` left empty) and close the issue, or close the issue once
   a build with the fix is 3 days old.

A version that only an earlier key signed stops the run at its signature:
sign it again first ("Change the signing key", step 2).

To rehearse it without changing anything, run the workflow with the current
`stable`'s own version as `source_tag`: it checks the images, then ends with
"stable is already".

### Withdraw the offline guide

A browser that opened the guide keeps a copy of it, and a small program that
answers with this copy when there is no internet (`website/sw.js`). If that
program goes wrong, taking the file away does not stop it: the browser goes
on with the one it has. Publish this in its place as `website/sw.js`, take
the registration out of `website/site.js`, and leave both online for a few
months. A visitor is rid of it at the next page they open.

```js
self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => event.waitUntil(
  caches.delete("guide").then(() => self.registration.unregister())));
```

`tests/site-offline.js` runs these lines at each change of the website.

### Release notes

Each promotion publishes the notes of the new `stable` on the releases
page, which Control Center's Update page opens ("What's new"). They
describe the system people install: what changed in Sterenn OS, the main
packages and every package change, how to get the version and how to go
back. A change to the website, the documentation, the
build or the tests is not listed. The Full Changelog link covers it.

- **Which pull requests are listed**: those that change the image or the
  live ISO (`Containerfile`, `build_files/`, `system_files/`, `iso_files/`),
  not counting the checks of the image build and the unit
  tests, and whose title does not start with CI, Tests, Docs, Website,
  Build, Lint, Chore or Refactor. Changes to the look alone (avatars,
  wallpapers, icons, themes, sizes, spacing) are not listed either: their
  pull request says `none`, and the areas Avatars, Wallpapers, Icons, UI
  harmony and those naming a theme are left out, as are the areas naming the
  website ("Image and site: ..."). Renovate's updates of the
  image are named under the packages. `.github/scripts/release-notes.py` holds the rules,
  and `--check` tests them (lint).
- **Sections**: the kinds of change of
  [Keep a Changelog](https://keepachangelog.com) (Added, Changed,
  Deprecated, Removed, Fixed, Security), then Known issues. A line is the
  pull request's title: under Fixed when the title starts with
  "Small fixes:" or "Fix", or when its summary starts with "fix"
  ("Updates: fix the progress row"), under Added or Removed when its
  summary starts with "add" or "remove", and under Changed otherwise. In each
  section it is grouped with the others of its area (the words before the
  first colon).
- **Security** is in every version after the first. It lists the Sterenn OS
  changes marked "Security:", then the Fedora security advisories fixed since
  the previous image, with their severity, their packages and a link to
  Bodhi. An advisory is fixed when dnf no longer lists it as missing. The
  section says so when there is nothing to list.
- **A "Release note" section** in a pull request's description replaces its
  title when the title speaks to developers, or when one pull request
  brings several changes: one line each, its kind first when it is not
  Changed ("Added:", "Removed:", "Deprecated:", "Fix:", "Security:",
  "Known issue:"), then "Area: text". `none` leaves the pull request out,
  except the lines after it that name their kind. The section is read only
  for authors who can write to the repository. A note changed after the
  merge reaches the release once it is written again (below).

  ```markdown
  ## Release note
  - Added: Files: Extract .7z and .rar archives
  - Fix: Virtual machines: VS Code opens with 3D acceleration turned on
  ```

- **A "Known issue:" that people can meet** also goes in the guide, in every
  language, under "Known issues" (`website/guide/*/troubleshooting.txt`).
  The change that fixes it takes it out.
- **Highlights**: a few lines written for users, at the top of the notes,
  for a version that deserves them. Give them in the `highlights` input
  when running `promote-stable.yml` by hand (Markdown, for example
  `- **Downloads:** files, videos and torrents from ten browsers.`). The
  weekly promotion has none.
- **To write a release again** (a note or highlights fixed): run
  `release-notes.yml` by hand with `rewrite` set to its tag, and
  `highlights` if they change. A release written again keeps its
  highlights otherwise. The first release also needs `previous`, the image
  it followed (`45.20261202.1` for `stable-20261203`).

## Live ISOs

`build-live-iso.yml` builds one ISO per image (with the live session files,
`iso_files/`, of the commit the image was built from) and installs each in
a virtual machine. `promote-stable.yml` runs it on the image about to become
`stable` and uploads the ISOs to Cloudflare R2 once `stable` has moved.

- **By hand on `main`**, it rebuilds the ISOs of the current `stable` and
  puts them online if the installed systems start.
- **By hand on another branch**, made from `main`, it puts the `testing`
  image in the ISOs, with the branch's `iso_files/`, installs them the same
  way and publishes nothing. They stay for a week in the run's artifacts, to
  try them on a computer: `gh workflow run build-live-iso.yml --ref <branch>`.
- Both ISOs together must stay under **10 GB**, R2's free tier. Over
  9.5 GB in the bucket, the upload warns and opens an issue. Over 10 GB, the
  new ISOs are not published. Each upload counts both ISOs of the run at
  their new size, as the uploads run side by side. Find what grew before
  publishing anything else.
- The release of each `stable` holds the signed checksum, the build
  provenance and the SBOM of its ISOs (`.github/scripts/release-files.sh`).
  They stay there once newer ISOs have replaced those online.
- An ISO's SBOM (`.github/scripts/iso-sbom.py`) is the signed one of the image
  it installs, with what is read from the finished ISO: the packages its live
  session adds, its Flatpak apps and its boot loader. The build fails when one
  of them is not found there. To check that an ISO is the one an SBOM
  was written for:

  ```bash
  gh attestation verify sterenn-live-amd64.iso --repo sterenn-os/sterenn \
    --signer-workflow sterenn-os/sterenn/.github/workflows/build-live-iso.yml \
    --predicate-type https://spdx.dev/Document/v2.3
  ```

- The bucket is the repository variable `R2_BUCKET`, and its public URL,
  which the website's download buttons use, is `ISO_BASE_URL`: the bucket's
  custom domain, `https://download.sterenn-os.org`. Its r2.dev address is
  rate limited and stays off. To move the ISOs to another bucket: give the
  R2 keys access to it, connect the custom domain to it, change
  `R2_BUCKET`, run this workflow by hand, then run the website workflow.
  Once the website links to the new bucket, delete the old one within a few
  days: the 10 GB free tier counts every bucket of the account.
- The ISO tool (titanoboa) is pinned to an older commit on purpose, and its
  Renovate rule is paused: its newer versions no longer have the recipe that
  `build-live-iso.yml` runs ([decisions.md](decisions.md#how-it-is-built)). The
  "Upstreams that stopped moving" issue says when to move
  ("An upstream that stopped").

## COSMIC updates

The COSMIC version is pinned in `build_files/cosmic-version`. When Fedora
ships a new one, `check-cosmic-version.yml` opens a pull request (label
`cosmic-update`), builds it and merges it if it is green. When it brings
something that [the roadmap](roadmap.md) and
[Decisions](decisions.md#left-out-on-purpose) wait for, take it off both.

When that pull request fails, the cause is usually one of Sterenn OS's
changes to COSMIC no longer fitting the new code:

- **Login screen** (`build_files/greeter/user-switch.patch`, applied with no
  fuzz). What it changes on the login and lock screens, to check again after
  regenerating it:
  - With 2 accounts or more, a row of account pictures in the place of the
    chosen account's picture and name (the users menu stays): 4 at most,
    with arrows on both sides from 5 accounts (dimmed at an end, where they
    keep their place). The row opens on the chosen account and follows it.
    The mouse wheel turns it too. The chosen account's picture is 96 px in
    its ring, exactly where the picture is with one account, the others 64,
    all standing on one line. The row grows or shrinks in 0.3 s. Names are 14 px,
    the chosen one's in semibold, the others dimmed a little. The row keeps
    its width, with even spaces between the pictures (28 px, 12 between the
    arrows). The pictures near the pointer grow where they stand, nothing
    else moves (16 px right under it, 4 between the arrows, but not the
    chosen one), following it, the one right under it with a faint ring. Picture
    sizes go by 4 px, which the software renderer draws on whole pixels:
    each picture stays sharp and centered in its ring, and the row is drawn
    whole at each change, or it would leave lines of its rings behind. The
    password field stays where it is with one account and on the lock screen.
    When the arrows show accounts the chosen one is not among, the field says
    whose password it waits for. Every picture is a disc, as in the
    tour and Parental controls, its selection ring centered on it, and an
    account without one gets COSMIC's default picture. The row is in
    `src/greeter/accounts.rs`, a file the patch adds: `greeter.rs` only
    calls it.
  - Account pictures are read up to 6,000 px a side (the default picture
    instead above that) and kept at 512 px at most.
  - With one account, its picture is 96 px (78 in COSMIC), as high as the
    date with either clock.
  - A login message (wrong password, login refused by parental controls)
    shows in a light box with an icon instead of red text, and is cleared
    when another account is selected. The room under the password field is
    kept for a message of three lines, so the panel keeps its size.
  - Nothing moves when another account is picked, while a password is checked
    or once it is refused: the password field, the message and the arrows
    stay in place (the pictures only slide within their row), wallpapers are
    decoded once, display settings the screens
    already have are not applied again, and Enter pressed before the new
    account's login asks for the password answers it when it does.
  - With several screens, Enter and Backspace work whichever one has the
    keyboard. COSMIC only passes the letters on to the password field.
    The lock screen forgets the password once it opened the session or was
    refused: Enter alone cannot send it again. `tests/greeter` tests this.
  - The keyboard layout button only shows with a layout to name (an account
    that keeps the system's keyboard has none).
  - The empty password field says "Password" in the screen's language. PAM
    asks for it in English.
  - The messages COSMIC has in English only are translated in Spanish and
    Italian.
  - The date and the time are in the text color, not the accent color, and
    the lock screen's panel is centered as the login screen's.
  - "Switch user" (`src/switch_user.rs`): a button on the lock screen, kept
    while the password is checked, the lock screen's logind LockedHint, and
    on the login screen a mark on the accounts whose session is open, which
    their password unlocks instead of starting a second session (see
    `/usr/libexec/sterenn-switch-user`). The open sessions are read again
    at each signal of logind, on one connection, and every 30 seconds.

  `check-cosmic-patches.yml` tries every change below on the main branch of
  COSMIC's code each Wednesday: its issue says which parts to adapt before the
  next release. When one patch cannot fit both the release that Fedora ships
  and that code, the adapted one goes beside it as `user-switch.next.patch`:
  the build takes it by itself once the other no longer applies, with a
  warning, and it is then renamed to `user-switch.patch`.

  To regenerate it against the new release (or against `master`, for the next
  one):
  1. Clone `pop-os/cosmic-greeter` and check out the new release tag (for
     example `epoch-1.12.0`).
  2. Apply the old patch with fuzz (`patch -p1 --fuzz=3 <
     user-switch.patch`), fix the rejected parts by hand, and check that it
     builds (`cargo check`).
  3. Write the new patch with `git diff > user-switch.patch`. It must still
     contain the marker comments `Sterenn OS: with 2 accounts or more` and
     `Sterenn OS: "Switch user"` (`src/switch_user.rs`).
- **Login screen's zbus** (`build_files/greeter/zbus.patch`, only its
  `Cargo.lock`, applied with no fuzz). It moves both zbus lines that the
  screens carry to the versions that fix RUSTSEC-2026-0740. When Fedora's lock
  has zbus 6.10.0 and 5.19.2 or later, the build skips the patch and says so:
  remove it, `old-zbus.sh` and their step in `build.sh`. Otherwise, in the
  clone above: `cargo update -p zbus@<the 6.x version> --precise 6.11.0` and
  `cargo update -p zbus@<the 5.x version> --precise 5.19.2`, undo the changes
  to other crates than zbus's own, and `git diff Cargo.lock > zbus.patch`.
- **Panel applets** (`build_files/applets/power-switch-user.patch`, "Switch
  user" in the power menu, applied with no fuzz). Regenerate it the same way
  from `pop-os/cosmic-applets`. It must still contain the marker comment
  `Sterenn OS: "Switch user"` (`cosmic-applet-power/src/switch_user.rs`).
- **Password dialog** (`build_files/osd/session-language.patch`, applied with
  no fuzz). Regenerate it the same way from `pop-os/cosmic-osd`. Drop it, with
  the rebuild, once `polkit_agent.rs` no longer registers with a fixed
  `en_US`.
- **"Switch user" now in COSMIC** (the login screen or applets build stops
  with "now has its own way to switch user"). COSMIC's own version replaces
  ours: remove `switch_user.rs` and the "Switch user" parts from both patches
  (the applets rebuild goes too if nothing else is left in it), the
  `sterenn-switch-user`, `sterenn-login-screen` and `sterenn-other-login-screen`
  programs, their services and polkit rule, the Super + Ctrl + Escape
  shortcut (custom shortcuts and the shortcuts sheet, unless COSMIC's own
  version uses it), and their checks in `build_files/99-tests.sh` and
  `tests/`. Keep the rule that a child account
  needs a parent's password to shut down while another session is open
  (`10-sterenn-parental.rules`).
- **COSMIC Store and Files** (`build_files/store/patch.py`,
  `build_files/filemanager/patch.py`). Each replacement must match exactly
  once (`build_files/cosmic_source.py`). The build log names the one that no
  longer matches: update its "before" text to the new code.
- **"in English only"** in the log of the login screen, COSMIC Store or COSMIC
  Files: `build_files/english_only.py` found texts that COSMIC does not have
  in one of our languages. Add them to the patch of the program (`translate()`
  in the two `patch.py`). The build goes on without them.
- **Compositor** (`build_files/compositor/patch.py`): five changes, the
  background color shown before the wallpaper (`CLEAR_COLOR`), two for
  screens drawn without a graphics card and two for virtual machines with 3D
  (virgl: window captures and apps' buffers). If one no longer matches,
  update its "before" text to the new code. Drop it once COSMIC does the
  same (each change says when). The VM test of the workspaces overview
  proves the two without a graphics card. The test VM has no 3D: check the
  virgl ones in a VM with 3D acceleration (the workspaces overview must open
  and VS Code must show its window) before dropping them.
- **Our apps** (`build_files/first_steps`) follow the libcosmic revision of
  the new COSMIC. Fix what `cargo clippy --all-targets -- -D warnings` and
  `cargo test` report.

New defaults reach existing accounts by themselves: the default migration
(`sterenn-migrate-defaults`) runs at each boot.

COSMIC 1.12 does not follow the size of a virtual machine's window (GNOME
Boxes, virt-manager), so `sterenn-vm-display` sets it with `wlr-randr`. The
boot test resizes the test virtual machine without it first, and adds a
notice to the run when COSMIC follows on its own: `sterenn-vm-display`, its
autostart entry and `wlr-randr` can go then. The login screen runs it too,
through `sterenn-greeter-session`, which also starts the SPICE agent there
(no session starts it): keep that agent, the login screen would not get the
window's size without it. The login screen also gives the screen the size
the picked account last had, so check that it follows there before dropping
the login screen's `sterenn-vm-display`.

## New Fedora release

`check-cosmic-version.yml` follows the Fedora release of Fedora's `latest`
bootable image, once Universal Blue builds NVIDIA's modules for it. Its pull
request for a new Fedora release is **merged by hand**: the
pull request build only boot-tests the image, not the ISO install, which
needs a published image. Once the merged commit is in `testing`, run
`build-live-iso.yml` by hand on a branch ("Live ISOs", above) and check the
install test: the next promotion stops there if the installer is broken.
A Fedora release that ships an older COSMIC than the pinned one is never
proposed.
What that release breaks shows months before: see the "What the next Fedora
breaks" issue, which `check-next-fedora.yml` writes again each week.

Each Fedora release gets fixes for about 13 months: its last day is
`SUPPORT_END` in the image's `/usr/lib/os-release` (Fedora 45: around
December 2027). Merge the next release's pull request at least a month
before that day. If the workflow has not proposed it by then, open the
pull request by hand: `BASE_TAG` and `BASE_IMAGE` in the Containerfile, and
`BASE_TAG` in `.devcontainer/Containerfile`.

`just verify-base` needs the key that signs the release's packages,
`build_files/verify-base/fedora-<release>.asc`. Those of the next two releases
are there already. Each Fedora image brings the ones after it, signed by its
own key (`/usr/share/pki/rpm-gpg/RPM-GPG-KEY-fedora-<release>-primary`): copy
the new one with each release.

Each release also brings its own star, before its pull request merges:

- The name is already in `build_files/release-names` (the lint refuses a
  Fedora release without one).
- Its wallpaper: draw it with `branding/wallpaper/release.py` (see
  "Release wallpapers" in `branding/README.md`).
- Its constellation for Explorer's missions: a `Constellation` with the
  release's star and its missions in
  `build_files/first_steps/src/missions_data.rs`, added to `ALL`, and its
  texts in the tour's catalog in every language. Without one, children
  keep the newest constellation there is.
- [The roadmap](roadmap.md): the two releases after it, and what is planned
  for the year to come. The lint refuses a pull request without them.

With the autumn's release, change the keys that last a year ("The project's
own keys and secrets").

## On an installed computer

Three parts of the system act at the start or the stop of a computer, with
nobody there to see. Each says in the journal what it did.

### The boot menu's lock

While an account has rules, editing an entry of the boot menu asks for a
password that nobody has. The parental service looks at what there is to
change and starts `sterenn-boot-menu@lock.service` or
`sterenn-boot-menu@unlock.service`, which write in `/boot` for it
(`parental_boot.rs`).

- **What it leaves**: `/boot/grub2/user.cfg`. Its first line says when the
  file is ours. One that holds an administrator's own password is never
  touched.
- **What happened**: `journalctl -b -u sterenn-parental-controls -u
  'sterenn-boot-menu@*'`. "The boot menu is not locked" comes with its
  reason, and the family check-up says it to the parents.
- **To open it by hand**: `sudo systemctl start sterenn-boot-menu@unlock`.
  The lock comes back at the next start while an account has rules. The guide
  tells how to choose a password instead ("Parental controls").

### The names in the boot menu

libostree names each version "Sterenn OS Polaris (F45.20261227.2) (ostree:0)".
`sterenn-boot-names.service` puts "Sterenn OS, current version of December 27
(F45.20261227.2)" in its place, in the system's language (`boot_names.rs`).
An update is written to the disk while the computer stops, so the service
does most of its work there, right after `ostree-finalize-staged.service`.

- **What it leaves**: only the `title` line of the files in
  `/boot/loader/entries` changes. An entry of another system keeps its own,
  and so do all of them when another system starts by itself.
- **With bootc and rpm-ostree**: the names are written under libostree's own
  lock (`/sysroot/ostree/lock`). When another program holds it for more than
  five seconds, they wait for the next start or stop.
- **A power cut**: GRUB reads `/boot` without its journal. Each new file is
  whole on the disk before it takes the place of the earlier one, in one
  step. A `.conf.new` file left there is read by nothing, and goes with the
  next update.
- **What happened**: `journalctl -u sterenn-boot-names`, with each name
  written. "The boot menu stays as it is" comes with its reason.
- **To have libostree's names back**: `sudo systemctl disable --now
  sterenn-boot-names`. They come with the next update.
- **A kernel option to take away**: `sudo unshare --mount
  /usr/libexec/sterenn-boot-names --without <option>` takes it from the
  version that runs, in the same way and for good: the next updates take
  their options from that version. An update that already waits for the
  restart has its options: restart first. The hooks that run at start
  (`system-setup.hooks.d`) use it. `rpm-ostree kargs` would write the version
  that runs a second time, and the earlier one would leave the disk, with "Go
  back". The image's tests refuse it in a hook. With a `/boot` on another file
  system than ext4 or btrfs, which only the installer's manual choices give,
  the option stays and the hook fails at each start.

### The return to the earlier version

`sterenn-start-watch.service` counts the starts of a version that has never
shown its login screen. After two in a row, the next start goes back to the
earlier version, if that one went well on this computer, and sets the new
one aside.

- **What it leaves**: in `/var/lib/sterenn/starts`, `good` (the versions that
  went well), `tried` (the one being tried, and its starts so far) and
  `never-shown` (the versions left by themselves, while they are on the
  disk: "Go back" does not return to them). In
  `/var/lib/sterenn/update-hold`, the version set aside, with `by-itself`.
  (Nothing follows the version when a person went back, `again` once it is to
  be used again at the next restart.)
- **What happened**: `journalctl -u sterenn-start-watch`
  (with each time bootc did not answer), and
  `journalctl --list-boots` for the starts that failed (`-b -1`, `-b -2`).
- **To try that version again**: choose it in the boot menu. To let the
  updates install it again, delete `/var/lib/sterenn/update-hold`. They go
  on by themselves with the version after it.
- **When several computers say so**, the fault is in the version: recall it
  ("Recall a stable").

## When CI fails

Open the failed run from the issue or the pull request, then the first red
step. The usual causes:

| Failure | Cause | What to do |
| --- | --- | --- |
| "Update stable to testing": the staged update is not the expected digest | A build published a new `testing` during the test | Re-run the failed job once |
| Image build stops at `just helpers-keys` | Fedora ships a new COSMIC before the update pull request | Wait for the daily `check-cosmic-version.yml` run, or run it by hand |
| `--check`: "Not in po/…" | An app text missing from its template or from a language | Add it to the `.pot` and every `.po` (see CONTRIBUTING.md) |
| `--check`: "No longer used, remove it" | A text of a template that no `TEXTS` list names: a new one missing from the list of its module, or one that no code shows any longer | Add it to its module's `TEXTS`, or take it out of the `.pot` and of every `.po` |
| "texts not translated in …, add them to build_files/app_translations/…" | A new Déjà Dup or Input Remapper whose own translation lacks texts | Translate the listed texts in that `.po` file (`apply.py` explains the merge) |
| Lint: clippy or rustfmt | A warning or unformatted Rust code | `cargo fmt`, then fix what `cargo clippy --all-targets -- -D warnings` shows |
| Lint: ruff | A Python mistake: an unused import or variable, a name never defined | Fix what `ruff check .` shows |
| Image build or helper stage: "verify-base.txt: unknown content", "verify-helpers.txt: unknown link" or another line that starts with one of these lists | Fedora's image has a file or a link that is not its packages' own, or lacks one of theirs, and that list of `build_files/verify-base` does not say so: Fedora changed it, or someone else did | Look for the change in Fedora's sources of the image ([the bootable one](https://gitlab.com/fedora/bootc/base-images), `fedora-kiwi-descriptions` for the container), read the file in the image, then write the line that the message gives in that list, through a pull request. "Unknown configuration" is about the image's settings for containers, the `config` lines of the list. "Without Fedora's signature", "another package key" and "a certificate that no package has" are never to be accepted |
| Image build: "The base starts, or gives rights to, other things than …" | The same, for Fedora's image and `02-desktop-base.sh` (`build_files/image-diff/base.txt`) | Check each line, as for the images' lists below |
| Image build: "The image changes its base or Homebrew's files otherwise than …", or the issue "Package names differ from build_files/image-diff" | A package, unit, right or key that `build_files/image-diff/<image>.txt` does not list, often from Fedora's updates. Testing builds of `main` still publish when package names alone differ. Anything else stops the build | Check each line (the dnf transaction in the log says what pulled it in), then write the list the log prints in that image's file, through a pull request. The issue closes after the next build of `main` that matches |
| Image build: `curl` fails on `geforcenow.flatpakrepo` (`50-services.sh`) | NVIDIA moved GeForce NOW's repository descriptor | Put the new address from NVIDIA's GeForce NOW for Linux instructions in `50-services.sh`. The image test checks that it still has the same key (`build_files/image-diff`) |
| "Test the whole system": something is "not on the list", "not on the page" or later than its last value | An update of Fedora or of an app brought a right, a site or a delay, or a change of ours did | See what brought it, then add it to the part's list with its reason (`tests/system/*.toml`), after the Privacy page in every language for a site, or fix it |
| "Check the details": a word "is not in the dictionary" | A mistake, or a word that the dictionary lacks | Fix the text, or add the word to `tests/spelling` |
| "Check the published site": a value of `tests/published-state.json` went down | A score or a record changed outside the repository | Set it right where it is published. Raise the value in the file once it is better |
| "Check app sources" | An app left Flathub or Homebrew, or changed its id | Replace or remove it in the first-boot list or the recipe |
| A virtual machine test: "SELinux refused what tests/selinux-refusals.txt does not explain" | A program of the image, or a new one of Fedora's, does what the policy does not let it | The log has the whole refusal: `scontext` is the program's domain, `path` or `name` the file. Correct the program or its label. When nothing is lost by the refusal, write its line with the reason |
| "Check app sources": `tests/app-permissions.txt` lacks a line, or has one that Flathub no longer has | A first-boot app reaches more of the computer than before, or less | Look at what it does with it. Write the line with its reason, or remove the app from the first-boot list. Take out a line that is gone |
| "Copied files" (weekly, in "Check app sources") | A project changed, or no longer has, a file that we copied from it (`build_files/copied-files.txt`) | Read its change (the log has the path), take what is useful into our file, then write the hash of the log in the list. The image does not wait for it: ours goes on working |
| "Rust and npm advisories" (weekly, in "Check app sources"), or "Dependencies" in the Lint | A crate of a `Cargo.lock` or an npm package has a published vulnerability | See "A vulnerable crate" below |
| "Workflow security" (weekly) | An action with a newly published vulnerability, or a pinned commit that is not the action's own | Update or re-pin the action it names. An accepted finding gets a `# zizmor: ignore[...]` comment with its reason. The check stops at medium: the low notes that `--persona auditor` adds are accepted as a whole (this repository's own actions named by their path, permissions without a comment, workflows without a concurrency group, jobs without a name, the runner's own paths written in a command) |
| "Development container" (weekly) | A package of `.devcontainer/Containerfile` left Fedora or changed its name, or a check needs a tool that the container lacks | Fix the package list there. The lint names a tool whose version differs from its workflow's |
| Image build: "No NVIDIA modules yet for the kernel …" (a warning) | Fedora has a kernel that Universal Blue has not built NVIDIA's modules for yet: `sterenn-nvidia` takes the one before | Nothing for some days. After that, the "Upstreams that stopped moving" issue names it (see "An upstream that stopped" below) |
| Image build: "NVIDIA's driver does not start at the card …" | A new version of NVIDIA's driver no longer supports its oldest cards, or takes older ones | Write the smallest `devid` without a `legacybranch` of `/usr/share/doc/nvidia-driver/supported-gpus.json` in `system_files/usr/share/sterenn/nvidia-oldest-card` and in the test of `edition.rs`. Change "GTX 16" wherever it is written: Tools, its translations, the guide, the website and `README.md`. People whose card left the list get the open driver at the next start: say so in the release note |
| "Stable image age and NVIDIA size": stable too old | No promotion for over 15 days | Find the failed `promote-stable.yml` run and its issue |
| "Stable image age and NVIDIA size": NVIDIA size | The NVIDIA edition is no longer about 2 GB more to download | Change "about 2 GB" in the apps and their translations (`grep -rn "About 2 GB to download" build_files/first_steps/src`) |
| "Failed 3 times: …" on a download (`apt-get`, `git`) | A mirror or registry down for more than a minute | Re-run the failed job once. If it fails again, check the service's status page |
| "Personal info" | An email address, home folder, phone number, private term, picture metadata or assistant's private link in a file, a commit, or the pull request's text or its earlier versions. A kind of file that the check cannot read | Take it out (invented names in tests, `exiftool -all=` on pictures), also of the earlier commits and versions: "Personal information" below. Commits are made with a noreply address |
| "Sign-off" | A commit without a `Signed-off-by:` line, or signed off by neither its author nor the pull request's author. On a branch of the coding assistant, a commit that does not name it (`Co-Authored-By:`) | `git rebase --signoff origin/main`, then push with `--force-with-lease` (CONTRIBUTING.md, "Sign your work"). For the assistant's line, `git commit --amend`. A person's own commit goes on a branch of another name |
| "All checks" | Another workflow of the same commit failed (the log names the first one, while others can still run), or was still running after 6 hours | Fix that one: "All checks" runs again with the next push. After a re-run of the other workflow alone, re-run "All checks" too |
| "All checks": "Did not start on …" | GitHub missed the pull request (`lint.yml`), or its change from a draft to ready for review (the others) | Push the next commit. For the others, making it a draft and ready again is enough |
| "All checks": "screen(s) changed that the description does not name" | The pull request changes how a screen of our apps looks | See "The screens of our apps" below |
| "All checks": "GitHub did not start CodeQL" | GitHub missed the pull request | Merge `main` into the branch, or push the next commit: each push starts an analysis |
| "All checks": "CodeQL did not pass" | CodeQL found a problem in the changed code, or GitHub lacks the result of a language ("configuration not found") | Fix the problem. For a false alarm, dismiss the alert with its reason, then re-run "All checks". For a missing result, merge `main` into the branch |

Never skip or disable a test to get green. If the same failure happens again
after a re-run, it is a real one.

Every download in CI, and the upload of the ISOs, is tried again before
failing a run: `.github/scripts/retry.sh` around a command,
`.github/scripts/apt-install.sh` for Ubuntu packages, `--retry-times 3` for
skopeo, `--retry` for curl. A new workflow step does the same, and installs
what a job needs before its long steps, so that a failed download costs
minutes, not a whole image build.

### What a pull request must not break

Beside the unit tests and the boot test, a pull request that changes the
image goes through what people do with it:

- **Journeys**: a family's use of the computer in French, on the image of the
  pull request (`tests/journeys/`). The boot test uses it in English. Both
  languages run when the pull request changes the journeys, on Mondays and
  before a stable promotion. A journey that fails is tried once more, from the
  state the computer had before it: passed the second time, it is a warning.
- **Update from stable**: a family that has used `stable` for a while
  (accounts, settings, a web app, the parental code, a backup on a USB drive)
  gets this image as an update. A file that is gone or changed fails the job
  and is named. When the change is meant, say who rewrites the file in
  `ALLOWED` (`tests/kept-files.py`). The computer then goes back, and returns
  by itself from a version whose login screen never shows.
- **Screens of our apps**, below.
- **A test for each fix**: a "Fix:" line in the Release note asks for a
  changed test, or for a line "No test: ..." in the Tests section that says
  why there is none. With several of them, that section has a line for each:
  this one, or "Test: `file or function`" with a test that sees the defect
  without the fix (`tests/check-fix-has-test.py`).

On a draft, the image build leaves out the journeys and the update from
stable, and its boot test is the short one. The update test
(`test-update.yml`) waits too. Marking the pull request as ready for review
builds its last commit again with all of them, and only then does it get the
check that the rule on `main` asks for. A draft suits a change that still
moves, with its review before the long tests. A change that is ready from the
start is merged sooner without one.

These jobs run beside the boot test, which takes longer. Each one builds the
image for itself: waiting for a shared copy would take longer than that. A
defect that got past them all needs a new check in the one that could have
seen it, and only there: look first for a test that already does the same
steps.

### The screens of our apps

The apps' unit tests draw every screen they lay out (`fits_check.rs`), and
each pull request compares them to the pixel with those of `main`
(`tests/app-screens.py`, the job "Screens of our apps" of the image build).
A change that only one page needed can move another one: "All checks" fails
until the description names each screen that changed, as soon as that job has
their list.

1. Open the run "Build container image" of the pull request. Its summary
   lists the screens, and its `changed-screens` artifact shows each one
   before and after, with the changed areas framed.
2. A screen that should not change is a regression: fix it.
3. Name the others in the description, between backquotes, with a word on
   what changes. `*` stands for any words: `tools/*` for all of Control
   Center, `*` alone for a change of font or theme.

   ```markdown
   ## Screens

   - `tools/Backup`: The date of the last copy is on its own line.
   ```

"All checks" starts again with the new description, without another image
build. A new screen needs no line. The COSMIC updates that merge themselves
(`check-cosmic-version.yml`) have the same summary, for information: look at
it when COSMIC's toolkit moved.

Icons are blank on these pictures, and COSMIC's own programs are not on
them. The screenshots of the boot test show both, compared with those of the
latest daily build in the same summary (`tests/screenshot-diff.py`), for
information: they come from a real system, where a few things move by
themselves.

### An upstream that stopped

The "Upstreams that stopped moving" issue names what we build from that is
older than it should be, with its limit
(`.github/scripts/upstream-ages.py`):

- **The base image, or Homebrew's image**: read the README and
  the last commits of its repository. A failed build comes back by itself
  within days. One that is no longer built needs another source: Fedora's
  packages get their security fixes at each build of ours
  (`05-fedora-fixes.sh`, `06-kernel.sh`), but nothing else of that image
  moves.
- **Another image** (Fedora's own, which compiles our programs, or NVIDIA's
  modules) **or a package repository** (negativo17's for Mesa, the codecs and
  NVIDIA's driver, Tailscale's): the same. Builds go on with its last
  packages, so nothing else tells.
- **titanoboa**, which makes the ISO: `build-live-iso.yml` holds it at the
  commit that projectbluefin/iso, where the setup of our ISO comes from, also
  builds with, as its newer versions no longer have the recipe that both run.
  Once that project moves on, move ours the same way, and turn its Renovate
  rule on again (`.github/renovate.json5`).
- **The kernel**: each build takes Fedora's newest (`06-kernel.sh`). When
  `testing` lacks it, look at the daily build. `sterenn-nvidia` alone waits
  for the modules of NVIDIA's driver: its build log has a warning with the
  kernel left out, and `ghcr.io/ublue-os/akmods-nvidia-open` lists those
  that have modules (tags `main-<Fedora>-<kernel>`). When `stable` lacks it,
  promote sooner ("The weekly stable promotion"). The days count from
  Fedora's build: for a new series, which Fedora tests for longer, the issue
  can open some days too soon.

A limit that no longer fits an upstream's own pace is changed in the script,
with its reason.

### A vulnerable crate

The apps' `Cargo.lock` is COSMIC's own, refreshed with each COSMIC version
(`build_files/first_steps/Cargo.toml`). When a crate of it, or of
`build_files/theme`, has an advisory:

1. Read the advisory: whether our programs use the affected part, and
   whether a fixed version exists.
2. With a fixed version, update that crate alone, in the folder of its
   `Cargo.lock`: `cargo update -p <crate> --precise <version>`, then
   `cargo test` and `cargo clippy --all-targets -- -D warnings`. Until the
   next COSMIC update the lock differs from COSMIC's: check that the lock
   that update brings has the fixed version too.
3. Without a fixed version that `cargo update` can take (none yet, or only
   one libcosmic does not build with): add the advisory to `[advisories] ignore` in `deny.toml`, with the reason
   and a date to look again (the next COSMIC update at the latest), and
   remove it then. The same for a crate of the lock that no program of the
   image uses (another system's, a test's): the daily check cannot tell.
   cargo-deny refuses an advisory accepted there while the lock holds a
   version with a compatible fix (`patched`): update that one instead.
4. Say the same in `docs/sterenn.openvex.json`, which scanners read (VEX):
   a statement for the flaw, with the status `not_affected`, its
   justification and why in a sentence, or `affected` and what people can do.
   Once the crate is updated, its status is `fixed`. Raise the document's
   `version` and set `last_updated` each time. The lint
   (`.github/scripts/check-vex.py`) refuses a flaw accepted without its
   statement, and a statement about a crate that has changed since.

`stable` needs the fix at most 15 days after the flaw is public and a fixed
version is out ([SECURITY.md](../SECURITY.md#flaws-found-by-tools)). The issue
"Security fixes waiting for stable" gives the day.

When a pull request conflicts with `main`, its CI does not run: merge `main`
into it first. In `.po` files, a conflict often ends on a `msgid` line whose
`msgstr` is outside the conflict markers. When keeping both sides, check that
every `msgid` still has its `msgstr` and that no text appears twice.

### Personal information

The repository is public, and so is what GitHub keeps of it: each commit of a
pull request, even once a later one corrects it, and the earlier versions of
a description or a comment. `tests/check-personal-info.py` reads them all
(`personal-info.yml`) and says where something is, never what. To repair:

- **In a commit of a pull request**: a new commit is not enough. Rewrite the
  branch (`git rebase --interactive`) and push it again. GitHub still shows the
  old commit to whoever has its address: when that matters, ask
  [GitHub Support](https://support.github.com/) to remove it.
- **In a description or a comment**: edit the text, then open its "edited"
  menu, choose the earlier version and delete it from the history. Then re-run
  the last "Personal info" run, then "All checks": deleting a version starts
  no run. An earlier title cannot be deleted, and the check does not read it.
- **In a commit of `main`**: its history is not rewritten. Take the text out
  of the files, and see that the next one is stopped sooner.
- **An invented name that it refuses** in a home folder: add it to
  `TEST_ACCOUNTS`, in the script.
- **A kind of file that it cannot read**: look at what the file says of its
  maker (`exiftool`, `strings`), then add it to `LOOKED_AT`.

Anywhere but in the commits and the description of a pull request that is not
merged, a finding opens the "CI failure: Personal info" issue. Close it by
hand: a later run is about another text. What someone from outside the project
writes is not read: the result would let them guess the private words. For the
same reason their pull requests are checked without these words, so look for
names there before you merge one.

`just hooks`, once per copy of the repository, makes git refuse a commit whose
message holds personal information, and a push that would publish some. It
looks for private words too when `PERSONAL_TERMS` is in the environment.

## Test coverage

Unit tests run at least 90% of the lines of the code the root programs are
built from (`build_files/first_steps/core`, `keys` and `pam`: the parental
service, the family folder, the family backup, the boot menu's names, the
torrent gate and the login checks, with the shared library), and 70% of the
apps' other windowless code. The tests' own lines do not count. No module goes
under 50%, or under the share `tests/coverage.py` gives it: what starts
programs or talks to the network is checked in a virtual machine instead. The
whole code, windows included, stays above 80%. The share of each app is given
too, without a floor.

Mutants are small changes to the code, made one at a time. At least 90% of
them make a test fail, in the root programs' code and in the linked
computers' service (`link`).

The same goes for the Shell scripts that run as root: at least 90% of the
small faults put in each make a check fail (`tests/shell-mutants.py`).
`tests/shell-mutants.toml` names their tests. The lint fails when a setup
hook, a script that a system service, a polkit action or a udev rule starts, or
a file that one of these reads with `source` is missing there.

`just coverage`, `just mutants` and `just shell-mutants` measure them
(`tests/coverage.py`, `tests/mutants.py`), and so does the weekly
[test measures](../.github/workflows/test-measures.yml) run, which opens an
issue when a measure falls below its floor. Started by hand on a branch, that
run opens no issue. Of the mutants, it takes those of the code that the branch
changes, and names the ones missed, without a floor. With `all_mutants`, it
takes them all, with their floor. The lines covered and the scripts always
keep theirs. After a change to a root program, `just mutants 3 main`
shows what its tests miss in what changed since `main`, and after one to a
script, `just shell-mutants <script>`. A
mutant of the programs that no test can notice (only what is logged changes,
an endless loop) goes in `build_files/first_steps/.cargo/mutants.toml` with
its reason. The lint fails when a line of that file names no mutant any more.

The code that reads what another person or computer wrote (a linked
computer's messages, list and answers, the parental controls' files and
filter log, the links given to Downloads, what browsers and the video tool
tell it) is fuzzed as well:
[tests/fuzz](../tests/fuzz/README.md) tells how to run a target and replay a
failure.

The root programs reach the system through `src/host.rs`: in their tests a
folder of the test's own stands in for it, with shell scripts for the
programs they start, so that the code that only touches the system is
tested too. A new module without a window comes with its unit tests: the
lint says so otherwise.

## A vulnerability report

Reports arrive as a private draft advisory in the Security tab
([SECURITY.md](../SECURITY.md) tells reporters how). Until the fix is
published, nothing about the flaw goes in an issue, a pull request, a commit
message or a comment: they are all public.

1. Within a week, answer in the advisory: whether it is confirmed on the
   current `testing`, and what comes next.
2. Fix it in the advisory's temporary private fork ("Start a temporary
   private fork" on the advisory page). CI cannot reach that fork: run
   `just lint`, then build the image and boot it in a virtual machine
   ([CONTRIBUTING.md](../CONTRIBUTING.md#build-and-start-the-image)).
3. Merge it from the advisory page ("Merge pull request"). The commit says
   what changes, not how the flaw is used.
4. Promote sooner (see "The weekly stable promotion"): `build.yml` by hand on
   `main`, then `promote-stable.yml` by hand, `source_tag` left empty.
5. Once `stable` has the fix, publish the advisory with the fixed version
   (`F45.YYYYMMDD`), ask GitHub for a CVE from the advisory page if it
   deserves one, and credit the reporter if they wish.

A flaw in a package Sterenn OS ships unchanged goes to its project instead
(SECURITY.md, "Scope"). The fix then arrives with the daily build.

### A flaw the project finds itself

Until `stable` has the fix, the pull request says what changes, not what was
possible. After that, a flaw of a published `stable` that a child, another
account, a program or someone on the network could have used is told, whoever
found it:

- Add a "Security:" line to the "Release note" of the merged pull request,
  one sentence on what was possible, then write the release again
  (`release-notes.yml`, `rewrite`).
- When it gave rights over the computer, someone else's files or a way around
  a child's rules, publish an advisory too (step 5 above).

### The regular full review

Beside the review before each promotion, the whole repository is read again
at regular intervals, and after a large change: what runs as root, the
children's rules, privacy, updates, the build and the release, then the
apps, the texts, the website and these documents. Each finding has a proof
(a file and its line, or a command and its output) and a severity, and the
threat model is compared with the code row by row. The report stays private
while it names flaws not fixed yet. The rules it holds the code to are those
of this folder: a rule it lacks is added here. It also compares the table of
[GOVERNANCE.md](../GOVERNANCE.md#members) with who has access on GitHub,
Cloudflare and the other accounts below, and the roadmap with what is under
way.

## Continuity

Sterenn OS can be kept going by someone else. What a maintainer holds,
outside this repository:

- An owner role in the GitHub organization `sterenn-os`: the repository, the
  images and their packages, the repository secrets and the `release`
  environment.
- The Cloudflare account: the domain `sterenn-os.org` (its DNS: the website
  itself is on GitHub Pages) and the ISO storage (R2,
  `download.sterenn-os.org`). After each change of the DNS records, export
  the zone (DNS, Records, Import and Export) to a file kept with the recovery
  codes: nothing else holds a copy.
- The Proton Mail account that receives and sends the mail of
  `contact@sterenn-os.org`. The domain's MX, SPF, DKIM and DMARC records go
  with it: `tests/check-published-state.py` lists them and looks at them every
  week. `p=reject` has mail that others send in the domain's name refused.
- The Google account that holds the domain in Search Console, and the
  account Bing Webmaster Tools signs in with.
- The GitHub account that owns the project's entry on bestpractices.dev
  (project 18523, the README's badge). The owner can give others the right
  to edit it, on the entry's page.
- The image signing key (see below). Keep a spare copy offline: without it,
  a new maintainer cannot publish updates that installed systems accept.
- The Mozilla account that signs the Firefox theme and the Downloads
  extension.
- The Chrome Web Store developer account that owns the Downloads extension's
  item there.

Keep the recovery codes of each account offline, with the key's spare copy.
Sigstore needs no account: GitHub's token signs the provenance.

When the maintainer is away, the images keep moving on their own: `testing`
every day, `stable` every Tuesday once its tests pass, and Renovate's small
updates. What waits for a person: a COSMIC update whose pull request fails,
a new Fedora release, a vulnerability report, and the "CI failure" issues.

When a piece is lost:

- The domain's registration at Cloudflare Registrar ends in December, with
  auto-renew on: keep the account's payment method current. Cloudflare renews
  it a month before its end, and `check-site.yml` fails when 25 days are left.
  If it is lost, or must change: "Move to another domain", below.
- The GitHub organization: keep its recovery codes and a second owner. If it
  is lost, the images need a new registry path, which installed systems only
  follow after `sudo bootc switch <new path>` by hand, and a policy for it
  (`build_files/10-system-files.sh`), signed with the key's offline copy.
- The signing key: with its spare copy, as a leaked key. Without it, as a
  lost one (both in "Change the signing key").
- The Cloudflare account: the ISOs can go to another bucket (R2 keys,
  `R2_BUCKET` and `ISO_BASE_URL`, then `build-live-iso.yml` by hand). The
  domain goes with the account it is registered in.
- The Mozilla account: the add-ons already installed keep working. New
  versions need new ids (`branding/firefox-theme/build.py`,
  `build_files/downloads_extension/manifest.json`), signed by another
  account, and Firefox's policy that installs them.
- The Chrome Web Store account: a new item, with its id in `CHROME_ITEM`.
  People who had the old one install the new one by hand.
- The Search Console, Bing or bestpractices.dev account: nothing people use
  depends on it. Prove the domain again from a new account with a DNS
  record, or open a new entry and change the README's badge.
- The Renovate app: pinned versions (Actions, crates, digests, the
  programs of the build scripts) stay as they are until someone raises them.
  Fedora's packages still come with every build.

### Move to another domain

A domain that lapsed can be bought by anyone, who then receives what goes to
the old address: people who open the guide from an installed system, the mail
to the project, the update requests of the two Firefox add-ons. For at least
30 days after its end the registrar can still restore it, maybe for a fee:
try that first.

A domain that is still ours stays renewed beside the new one, as systems that
have not updated ask for it. What starts with "Lost" is only for one that is
gone, what starts with "Still ours" for one that is not.

1. In one pull request, change the address everywhere that
   `git grep -nE 'sterenn-os\\?\.org'` finds it: the apps, scripts and polkit
   policies, the website, the workflows and the tests. Check first what a
   stranger could use:
   - The contact address: `SECURITY.md`, `website/templates/`,
     `website/i18n/` and `website/guide/*/privacy.txt`.
   - `update_url` of the two add-ons (`build_files/downloads_extension/manifest.json`
     and `branding/firefox-theme/build.py`): raise their versions and have
     them signed ("Signing and secrets").
   - The sites always open to a child, `TECHNICAL` in
     `build_files/first_steps/src/parental_sites.rs`.

   For a name that does not end in .org, change the registry that
   `tests/check-published-state.py` asks too (`REGISTRY`).
2. Lost: in the same pull request, change the order of the add-ons in
   `Extensions.Install`, in
   `system_files/usr/share/sterenn/firefox/policies/policies.json` and
   `build_files/99-tests.sh`. An installed add-on looks for its updates at
   the old address only. When this list changes, Firefox installs the image's
   add-ons again, those that a person removed too, and turns our theme on. In
   the other browsers based on Firefox, people remove the extension, close the
   browser and open it again, then add the extension from Downloads, which
   offers it once the browser has run 20 seconds without it.
3. Lost: until the new domain is ready, take the old one out of the
   repository's Pages settings. The website then answers at
   `https://sterenn-os.github.io/sterenn/`. For the ISOs, turn on the bucket's
   r2.dev address, put it in `ISO_BASE_URL` and run the website workflow.
4. Set up the new domain: import the exported DNS zone with the new name, then
   change what is set outside the repository:
   - On GitHub: the custom domain in the Pages settings, the variable
     `ISO_BASE_URL`, and the website of the repository and of the
     organization.
   - Still ours: as soon as the Pages settings have the new domain, the old one
     leads nowhere. On Cloudflare, set its website records to "Proxied" and
     add a redirect rule from each of its pages to the same page of the new
     one, which the installed add-ons follow too. Its mail and its address of
     the bucket stay.
   - On Cloudflare: the bucket's custom domain, the redirection of its first
     page to the website's install page, "Always Use HTTPS".
   - At Proton Mail: the domain and its address. The verification and DKIM
     records that it gives for the new domain replace the imported ones.
   - Search Console, Bing Webmaster Tools, the project's entry on
     bestpractices.dev and the add-on's page in the Chrome Web Store.
5. Promote a `stable` with the change at once, by hand. Its commit is also the
   one the website is built from. Lost: once the website links to the new
   address of the bucket, turn its r2.dev address off again.
6. Say it at the top of the README, in the release notes and in a pinned
   discussion: a system opens the old address until it has updated. Lost: say
   there too who has to remove the extension and add it again.

### Give someone access

In this order, for a person or an app, and again for each further right:

1. The review of GOVERNANCE.md ("Becoming a maintainer"): the changes they had
   merged, how they work with others, who they are.
2. A pull request that adds them to the table of
   [GOVERNANCE.md](../GOVERNANCE.md#members), with the access they get and, in
   its description, what the review looked at.
3. Once it is merged, the access itself, no more than the table says.
   Two-factor authentication is required in the organization.

When someone leaves, the access goes first, then their line of the table, then
every secret and key they could read ("Change the other secrets").

### Without the coding assistant or the project notes

Most changes are written with a coding assistant, which keeps working notes
outside this repository. Nothing depends on them:

- What runs on its own ("What runs on its own", above) does not use the
  assistant.
- What a maintainer needs is in this repository: this page,
  [architecture.md](architecture.md), [interface.md](interface.md),
  [threat-model.md](threat-model.md) and the choices already made in
  [decisions.md](decisions.md). A choice counts once it is written there.
- The checks are the same for every change, whoever or whatever wrote it.
  Without the assistant, new features can wait. Security fixes and the
  weekly promotion go on.

After four weeks with an open "CI failure" issue or a vulnerability report
without an answer, the project counts as paused: an organization owner says
so in a line at the top of the README, until someone takes it over. Keep a
second owner the maintainer trusts in the organization, so that this does
not depend on one person. A new maintainer gets the owner role, the
Cloudflare account and the key from an owner, then reads this page from the
top.

## Signing and secrets

- Images are signed with cosign once pushed, before any channel tag moves.
  The public key is `cosign.pub` in this repository, and installed systems
  check it before any update (`policy.json`, scoped to `ghcr.io/sterenn-os`).
- Each image and live ISO built from `main` also gets a build provenance
  attestation (SLSA), signed with a short-lived Sigstore certificate and
  kept by GitHub: it names the workflow that built it
  (`build-image.yml`, `build-live-iso.yml`), the commit and the run. The
  build steps run in those reusable workflows, and the attestation in a job
  of its own, so no build step holds the token that signs it. An ISO's SBOM
  is attested the same way, and the release takes it from there. An image
  reaches a channel tag only once attested. `promote-stable.yml` checks the
  provenance of both images and stops when it is missing or does not match
  (a warning when a tag was given by hand: older images have none). The
  signature remains what installed systems require. The guide gives users
  the `gh attestation verify` commands ("Check a download").
- GitHub's provenance names the event and the branch of a run, not its
  inputs. So nothing typed by a person decides what a published image or ISO
  holds: the forms of `build.yml` and `build-live-iso.yml` are empty. The
  workflows that call others give them the rest (`build.yml` to
  `build-image.yml`, and `promote-stable.yml` the `image_tag` and `attest` of
  `build-live-iso.yml`), and the ISOs built for a tag given by hand are
  tested, not published. Keep it that way when changing these workflows.
- The helper stages come from the Actions cache, which any workflow run on
  `main` can write to. `build-helpers.yml` attests each stage it builds and
  saves there (its digest and cache key), and `main`'s image builds use a
  cached stage only when that attestation checks out
  (`.github/actions/helper-stage`). Any other stage is built again in the
  image build, with a warning. A stage built twice from the same inputs
  gives the same files, so what an image holds does not depend on the cache:
  keep dates and random names out of what a stage builds. The "Attest the
  stages built" jobs list the digests to compare. Image builds of `main` do
  not restore the compiled Rust dependencies either (restored by prefix, for
  pull requests only), so a COSMIC program built for `main` takes a few
  minutes more.
- The README's badge says that these builds meet
  [SLSA Build Level 3](https://slsa.dev/spec/v1.2/build-track-basics)
  (specification v1.2). It rests on the three points above, and on builds
  that only run on GitHub's own runners: no build step can forge the
  provenance, the provenance names every input, and the cache cannot change
  what is built. A change that breaks one of them takes the badge down:
  `tests/check-release-steps.py` refuses an input, a variable or a secret
  that reaches a build of the workflows that attest, a build step beside the
  token that signs, another runner, and a cached stage used without its
  attestation.
- What a person types in the form of a workflow ("Run workflow") must look
  like what it stands for, a tag or the number of a run for example, or the
  run stops before anything uses it (`.github/scripts/check-inputs.sh`). A
  new input is a choice or a boolean where it can be. One that takes any
  text goes through that script, or `tests/check-release-steps.py` refuses
  the pull request.
- The private key (`SIGNING_SECRET`) and the R2 keys (`R2_ACCESS_KEY_ID`,
  `R2_SECRET_ACCESS_KEY`, `R2_ACCOUNT_ID`) are only in the GitHub environment
  `release`, which only `main` can use. Pull requests never see them, and
  neither do the jobs that build or test: only the jobs that sign or
  publish what those built (the sign job of `build-image.yml`, the publish
  jobs of `build-live-iso.yml` and `promote-stable.yml`) take that
  environment. The job that moves `stable` takes it too, so that only `main`
  can run it.
- GitHub's secret scanning and push protection are on (repository
  settings, "Advanced Security"): a push holding a known kind of secret is
  refused.
- `PERSONAL_TERMS`, a repository secret: private words that the personal info
  check also looks for (a name, a town), one per line. The words of one line
  count together (a first name and a surname). Only where a word is found
  shows in the log, never the word. When the secret is empty, the check fails
  but for the pull requests of forks, which cannot read it.
- Losing the signing key breaks updates for every installed system. To
  change it, images carry the signatures of both keys for a while (below).
- The NVIDIA image's kernel modules are signed with Universal Blue's akmods
  key. Users enroll it once (`ujust enroll-secure-boot-key`, password
  `sterennos`).
- The Firefox theme (`branding/firefox-theme`) is signed by Mozilla: Firefox
  installs only signed add-ons. When a branch changes it, run "Sign add-on"
  (`sign-addon.yml`) from `main`, with the name of the branch. Nothing goes to
  Mozilla otherwise. It has the theme signed as an unlisted add-on (no public
  page) with the secrets `AMO_JWT_ISSUER` and `AMO_JWT_SECRET` of the
  environment `mozilla`, an addons.mozilla.org API key of the Mozilla account
  that owns the theme. That environment takes `main` only and has a required
  reviewer, so each file sent waits for a maintainer's approval. Keep no copy
  of its two secrets among those of the repository, which any branch's run
  can read.
  The signed file then goes into the branch by hand (the workflow's summary
  gives the two commands). Only that account can sign new versions of the
  theme's id. Mozilla checks the file with its own linter before it takes the
  version: the log shows what it says, and a refused file does not use up the
  version. When its approval takes longer than a run waits (40 minutes), run
  the workflow again: it fetches the version once approved instead of sending
  it again (`.github/scripts/mozilla-sign.py`). Later versions reach
  Firefox from the site, as the extension's do (below).
- The Sterenn Download Manager extension (`build_files/downloads_extension`)
  is signed the same way, by the same workflow. Its signed file is
  `system_files/usr/share/sterenn/firefox/sterenn-downloads.xpi`. Raise the
  version in its `manifest.json` with every change. Firefox installs that
  file once (policy). Later versions reach Firefox and the browsers based on
  it from the site: at each stable, the site publishes the file of stable's
  commit and `extensions/updates.json`, the address the manifest's
  `update_url` names (`website/extensions.py`). Keep that address.
- The same extension goes to the Chrome Web Store, for the browsers based
  on Chrome, by hand on the store's dashboard, with the developer account
  that owns its item. `python3 build_files/downloads_chrome/build.py pack
  OUTPUT.zip` makes the package (the keys only Firefox reads left out), and
  `listing` prints the store's texts in every language and the privacy
  tab's answers (`listing.json`). The item's id goes in `CHROME_ITEM`
  (`downloads_browser_list.rs`) once the store published it: Settings then
  shows Chrome, Brave, Chromium, Edge and Vivaldi, and the guide's Downloads
  section names them.

### The project's own keys and secrets

| What | Kept in | Read by | Changed |
| --- | --- | --- | --- |
| Signing key (`SIGNING_SECRET`) | Environment `release`, and a spare copy offline | The jobs that sign an image or the checksum of an ISO | When it leaked, is lost, or a person who had it leaves. Not for its age: each computer has to learn the new one |
| R2 keys (`R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`), with the account's id (`R2_ACCOUNT_ID`) | Environment `release` | The jobs that publish the ISOs, and the one that looks for room for them | Once a year |
| Mozilla keys (`AMO_JWT_ISSUER`, `AMO_JWT_SECRET`) | Environment `mozilla` | "Sign with Mozilla", once a maintainer approves | Once a year |
| A job's own token (`GITHUB_TOKEN`) | Nowhere: GitHub makes one for each job | That job, with the rights it declares | It ends with the job |

- **Store**: a key goes in the environment of the jobs that use it, never
  among the secrets of the repository, which a run of any branch can read
  (`PERSONAL_TERMS` is there, and opens nothing). It is never in a file of the
  repository, an issue, a log or a message.
- **Access**: only the members listed in
  [GOVERNANCE.md](../GOVERNANCE.md#members) can set a key, and GitHub does not
  show it again. A job gets the keys it uses, by name. A new key gets the
  rights it needs and no more.
- **Change**: at once when someone else may have seen a key (in a log, on a
  lost computer, through an Action taken over in a job that had it), and when
  a person who could read it leaves. The keys that last a year also change
  with the autumn's Fedora release ("New Fedora release"). The steps, and
  when the old key goes, are in "Change the signing key" and "Change the
  other secrets", below.

### Keys and certificates from others

| Whose | What it does here | Ends | If it changes |
| --- | --- | --- | --- |
| Microsoft's Secure Boot certificates | A computer's firmware trusts Fedora's boot loader through them | Those of 2011 in June 2026 (a loader they signed still starts, nothing new is signed with them). Those of 2023 in June 2038 | A computer without those of 2023 refuses a loader signed with them only: the guide's "The computer does not start" says what to do |
| Universal Blue's akmods key | Signs the NVIDIA image's kernel modules | June 2124 | Each NVIDIA computer enrolls the new one (`ujust enroll-secure-boot-key`) |
| Universal Blue's image key | Signs the kernel modules' image and Homebrew's | No end date | The build stops at the signature |
| Fedora's package keys, one per release | Sign the packages, and so Fedora's two images (`just verify-base`) | No end date | They come with the new release ("New Fedora release") |
| Flathub's and NVIDIA's (GeForce NOW) | Sign the apps | See `gpg --show-keys` | `build_files/image-diff` names the new fingerprint, and the build stops |
| negativo17's (NVIDIA's driver, codecs) and Tailscale's | Sign their packages | See `gpg --show-keys` on the `gpgkey` of their repository files | The build stops at the signature of the packages |
| Mozilla's certificates of the two signed add-ons | Firefox accepts them | December 2036 | Any new version gets a new one |
| yt-dlp's key | Signs the tool that fetches videos | No end date | The build stops at its fingerprint (`99-tests.sh`) |
| Sigstore's roots | Verify the build provenance | Renewed by the Sigstore project | `cosign` and `gh` fetch them |

### Change the signing key

Installed systems take only images signed with the key they hold
(`/etc/pki/containers/sterenn.pub`, the image's copy of `cosign.pub`). An
image can carry several signatures, and one that the system knows is enough.
So images are signed with both keys for a while: the old signature lets in
every computer, however long it was off, and the image brings the new key.
From then on, that computer refuses what only the old key signed.

1. In an empty folder, make the new pair with
   `COSIGN_PASSWORD= cosign generate-key-pair` (the workflows sign with a
   key that has no password), and keep the private key offline, next to the
   spare copy of the current one.
2. Sign the published images again with the new key, and their SBOMs, which
   the ISOs are made with: `stable`, the builds that wait for their promotion
   and the older versions people can go back to. In the repository's folder,
   with `NEW` set to the path of the new private key, after
   `cosign login ghcr.io` with a token that can write packages, and with
   cosign 3, the version the workflows install (`cosign-release` in
   `build-image.yml`):

   ```bash
   for image in ghcr.io/sterenn-os/sterenn ghcr.io/sterenn-os/sterenn-nvidia; do
     skopeo list-tags "docker://${image}" | jq -r '.Tags[]
         | select(test("^(stable|testing|latest|dev|stable-[0-9]{8}|[0-9]+[.][0-9]{8}([.][0-9]+)?)$"))' \
       | while read -r tag; do skopeo inspect --format '{{.Digest}}' "docker://${image}:${tag}"; done \
       | sort -u | while read -r digest; do
           cosign verify --key cosign.pub "${image}@${digest}" < /dev/null > /dev/null \
             && COSIGN_PASSWORD='' cosign sign -y --new-bundle-format=false --use-signing-config=false \
               --key "${NEW}" "${image}@${digest}" < /dev/null \
             || echo "NOT signed again: ${image}@${digest}"
           cosign verify-attestation --key cosign.pub --type spdxjson --insecure-ignore-tlog=true \
             "${image}@${digest}" < /dev/null | head -n 1 \
             | jq -c '.payload | @base64d | fromjson | .predicate' > "${NEW}.sbom"
           [ -s "${NEW}.sbom" ] \
             && COSIGN_PASSWORD='' cosign attest -y --new-bundle-format=false --use-signing-config=false \
               --tlog-upload=false --key "${NEW}" --type spdxjson --predicate "${NEW}.sbom" \
               "${image}@${digest}" < /dev/null \
             || echo "SBOM NOT signed again: ${image}@${digest}"
         done
   done
   ```

3. Open one pull request, with the new public key in `cosign.pub`, and a
   second `cosign sign` in `build-image.yml` ("Sign container image") that
   uses `SIGNING_SECRET_PREVIOUS`. That secret goes by name wherever
   `SIGNING_SECRET` does: `build-image.yml` declares it (`workflow_call`,
   `secrets`), and `build.yml` passes it on. The step's new variable also goes
   in the `sign` case of `tests/check-release-steps.py`. Right before merging
   it, put the old private key in `SIGNING_SECRET_PREVIOUS` and the new one in
   `SIGNING_SECRET` (environment `release`). A build of `main` caught in
   between stops at its signature, before any tag moves.
4. Run `build-live-iso.yml` by hand, so that the ISOs online have their
   checksum signed with the new key. The guide's commands ("Check a
   download") then work with the new key.
5. A year later, take the second signature out and delete
   `SIGNING_SECRET_PREVIOUS`. A computer that was off all that time needs the
   new key by hand, as with a lost key.

**A key that leaked:** the same steps, at once. Before step 2, check the
provenance of the images (the guide's `gh attestation verify` commands): the
old signature proves nothing any more. After step 4, run `build.yml`, then
`promote-stable.yml`, both by hand, with `source_tag` left empty. Each
computer refuses the leaked key once it runs that version. Take the second
signature out a few weeks later. From the pull request to the new `stable`,
count about four hours of builds and tests.

**A key that is lost, without a spare copy:** new images only carry the new
signature, and installed systems refuse them until each one gets the new key
by hand. The release note gives the command:

```bash
sudo curl -fo /etc/pki/containers/sterenn.pub https://raw.githubusercontent.com/sterenn-os/sterenn/main/cosign.pub
```

Promote with "skip tests" ticked then, as the update test starts from a
`stable` that refuses the new key. The ISOs are built again after it.

Rehearsed on 2026-12-26 in a virtual machine, with throwaway keys and a
registry of its own (48 minutes). A computer that only had the old key took
the image signed by both with its automatic update, then an image signed by
the new key alone, and refused an older version until it was signed again.
With the new key alone, it refused the update until the key was copied by
hand. That copy then counts as the image's own file, so a later change of
key reaches it.

### Change the other secrets

- R2 keys (`R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`, environment
  `release`): a new R2 API token in Cloudflare, with read and write on the
  bucket only. Put both values in the environment, run
  `build-live-iso.yml` by hand to prove the upload, then delete the old
  token.
- Mozilla keys (`AMO_JWT_ISSUER`, `AMO_JWT_SECRET`, environment `mozilla`): new
  credentials in addons.mozilla.org's Developer Hub ("Manage API Keys"),
  which revokes the old ones, then both secrets. The next theme change proves
  them.

## The rule on main

`main` takes a change only through a pull request, and only once "All
checks" (`all-checks.yml`) passed on its last commit. No one can push to it
directly, force a push or delete it, maintainers included. "All checks"
waits for CodeQL's result and for every other workflow run of the commit, so
it is the only check the rule names. The others run only when their files
change, and a check the rule names but that does not run keeps a pull
request waiting forever. On a draft, it has another name ("Checks of the
draft"), which the rule does not count. GitHub does not run CodeQL on the pull
requests of forks, so theirs are merged without its result.

A branch pushed with the workflow token starts no workflow, and the runs of
a pull request opened with it wait for a person's approval ("All checks"
leaves them out). The workflows that open one start "All checks" on its
branch (`.github/scripts/all-checks-run.sh`), then merge it at the commit
that passed: the README versions after a promotion (`release-notes.yml`)
and the COSMIC update (`check-cosmic-version.yml`). A new one does the
same. They need "Allow GitHub Actions to create and approve pull requests"
in the repository's Actions settings.

## Pull requests that wait for a person

- **A major Renovate update** (it never merges itself). Read the release
  notes of the new version for removed options and changed defaults, then
  look at what uses it here: `git grep` its name. For an Action, check its
  inputs in the workflow. For an image, the image test and the boot test of
  the pull request prove it. Merge once every check is green, as any change.
- **Add or remove an app** that Sterenn OS offers:
  - Install apps (Tools): its line in `build_files/first_steps/src/apps.rs`
    (Flathub id). Check by hand that the id is on Flathub: the weekly check
    covers the first-boot apps and the recipes, not these lists.
  - First boot: `system_files/usr/share/flatpak/preinstall.d/sterenn.preinstall`
    and `system-flatpaks.Brewfile` (for `ujust reset-default-apps`). An app
    of the dock also goes in the dock's `favorites`, which the live ISO
    reads to carry it. The lint then asks for the guide's dock list.
  - A Web apps site: its line in `SITES` (`webapps.rs`). The screenshot test
    draws each one (`tests/vm-lib.sh`).
  - The guide says where each app is (`website/guide/*/apps.txt`, one per
    language): change it with the list. A text shown in the apps goes in
    the templates and every `.po` (CONTRIBUTING.md).

## Update size

`just chunkah-rechunk` splits the image into 127 layers of packages. A
layer stays the same from one build to the next while its files do not
change, so an update only downloads the layers that did:

- `95-layers.sh` gives every directory the time 0, as installed systems do.
  A package that adds a file under a shared directory (`/usr/lib/.build-id`)
  would otherwise change that directory in most layers. Fontconfig keeps its
  caches for a directory at 0, while any other fixed time makes it write
  them again.
- The files every build writes again (its version, the package database,
  caches made by the installs) form a component of their own, in one small
  layer.
- `60-initramfs.sh` builds the initramfs without the build's version, so the
  same packages give the same 215 MB file.

Measured on published images: a build that added one rpm downloads about
590 MB instead of 2.4 GB, and two builds with only our own changes differ by
about 200 MB instead of 550 MB. A change to the packing itself (chunkah's
version, these steps, the number of layers) makes the next update download
most of the image once.

## Boot figures

The boot test of each build says in its run when the login screen came, the
memory used there, and how much the first start downloads and takes on the
disk. `just boot-figures` lists the last builds of `main` side by side. It is
a virtual machine on a shared computer: only a change that lasts means
something. A login screen slower than the limit of `tests/vm-boot-test.sh`
gives a warning.

## Old images

`clean-images.yml` only lists what it would delete. Run it by hand with
"delete" ticked to delete versions older than 90 days, and those that never
got their signature after 7. It always keeps every `stable-YYYYMMDD` image, so
users can roll back to any past stable.

A build of `main` pushes and signs each image under its own tag (the
version, or `dev-<commit>`) before its twin has passed. When the twin fails,
that image keeps its own tag although no channel tag moved: nothing
follows it, and `clean-images.yml` lists it after 90 days. When the signature
itself fails, installed systems refuse the image. A re-run of the
failed jobs within a week moves the channel tags, unless they already hold
a later commit. The weekly promotion starts from the tags of `sterenn`,
so a version that only `sterenn-nvidia` has is never promoted.
