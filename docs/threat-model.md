# Threat model

What Sterenn OS protects, from whom, and how far. It is the basis for a
security review and for deciding what a change must not weaken. Each
threat has a status:

- **Tested**: a test named in the row checks it on every image build,
  pull request or promotion ([architecture.md](architecture.md), "Tests").
  The row holds as long as that test passes.
- **Documented**: the behavior is described in the code and the guide, but
  no test checks it from end to end.
- **Out of scope**: not defended against. Where it matters to families,
  the guide says so ("What parental controls cannot stop").

## Who uses the computer

| Role | Account | Can |
| --- | --- | --- |
| Parent | Administrator, with a password | Everything on the computer: install and remove, set each child's rules, answer requests, change the system |
| Other adult | Standard or administrator account, no rules | Their own files and sessions. With an administrator account, what a parent can |
| Child | Standard account with rules (`/var/lib/sterenn/parental-rules/`) | Their own files and the apps their rules allow, within their screen time and outside bedtime. They can ask a parent for more |
| Maintainer | Merges to `main` on GitHub | Changes what every installed system runs at its next update. The signing key is only reachable from `main` (GitHub environment `release`) |

The parent's password is the boundary: whoever knows it is a parent.

## What is protected

| Data | Where | Who can read it | Kept |
| --- | --- | --- | --- |
| Each person's files | Their home folder (mode 700) | That person | Until they delete them. A removed account's folder stays, root's alone: the next account made gets its user id (`family_folder.rs`). What it left in the Family folder stays the family's |
| A child's rules | `/var/lib/sterenn/parental-rules/<user>.json` (640, root and `wheel`, an ACL for the child) | The parents and that child | Until the account stops being a child or is deleted (`sterenn-parental-daemon forget`) |
| A child's screen time today | `/var/lib/sterenn/parental-controls/<user>.json` | The parents and that child | The day |
| A child's history (time and hours of each day, time per app) | `/var/lib/sterenn/parental-controls/<user>.history/`, one file a month | The parents | A year of days |
| Sites refused to a child who only opens allowed ones | `/var/lib/sterenn/parental-controls/<user>.refused` | The parents | A day, 20 sites at most |
| Apps a child installed in their own account | `/var/lib/sterenn/parental-controls/<user>.own-flatpaks` | The parents | While they are installed |
| A child's requests and the answers | `/var/lib/sterenn/parental-controls/` | The parents and that child | Ten requests at most, for what was refused lately. What an answer allows lasts until midnight |
| The parental code | `code.hash` (yescrypt), with the codes typed (`code-attempts`) | root, the parents for the attempts | Until a parent changes it |
| Names a child's account asks for while sites are blocked for them | Memory of `sterenn-parental-daemon` | root | Seconds, never written to the disk |
| Keys of the linked computers | `/var/lib/sterenn/family-link/` | root | Until unlinked |
| What a linked computer knows of the children here (name, picture, time rules, today's time, requests) | `/var/lib/sterenn/family-link/remote/` of that computer | Its parents | Until unlinked |
| The family backup | A USB drive a parent chose, restic copies encrypted with a password unless the parent chose none | Whoever has that password, or the drive when there is none. Each person opens their own copies, an administrator everyone's | One a day for a week, one a week for a month, one a month for a year. Those of a removed account stay on the drive until someone erases them there, for an administrator alone: a new account with the same name does not get them |
| Notes of the family board | `/var/lib/sterenn/board/<user>/`: a box for each account, which the others cannot list | The person they are for, and their author. Another account that knew a note's name (32 random hex digits) | 30 days once read, or until the account is removed. What a removed account left for others goes when their session looks at their box, unless another account got its user id before: the note is then shown as that one's |
| Whose family board a parent turned off, and since when | `/var/lib/sterenn/board-off/<user>.<user id>`, an empty file | Every account: the others' boards do not offer to write to that person | Until the board is on again, or the account is removed |
| The accounts there are or were (name, user id, dates, former names) | `/var/lib/sterenn/accounts.json` and its copy (640, root and `wheel`) | The parents | 180 days after an account is removed: the earlier version of the system may still have it (`accounts_seen.rs`) |
| What a person's programs wrote in the journal, and the memory of those that crashed | `/var/log/journal/<machine>/user-<user id>*.journal`, `/var/lib/systemd/coredump/` | That person and the administrators | The journal until newer lines need its room, the crashes 5 days. Both go when the account is removed (`family_folder.rs`): the next account made gets its user id |
| The system's own journal, which names the accounts | `/var/log/journal/<machine>/system*.journal` | The administrators | Until newer lines need its room, a removed account's too |
| Passwords | `/etc/shadow` (yescrypt) and `/etc/shadow-`, as it was before the last change | root | A removed account's: until the next change of an account or a password. The earlier version of the system keeps its own `/etc` until an update takes its place |
| What the computer runs | The signed image (`cosign.pub`, `/etc/containers/policy.json`) | Everyone | Until the next update |

## What is decided on the computer, and what by others

- **On the computer**: screen time, bedtime, the apps a child may run and
  the answers to requests. They work without the internet, and the clock
  and the time zone need a parent's password.
- **CleanBrowsing**: with the web filter on, the names of the sites a
  child's account opens go to its family filter, which decides what is
  blocked. Sterenn OS decides only the exceptions a parent added.
- **Linked computers**: a parent can answer from another Sterenn OS
  computer of the home. The rules and every decision stay on the child's
  computer, which checks each answer's signature.
- **Updates**: the image comes from GitHub's registry, built by this
  repository's workflows. Fedora's packages, COSMIC and Flatpak apps come
  from their projects. The guide's "What Sterenn OS sends" lists every
  service the system contacts.

## Threats

### Children's rules

| Threat | What answers it | Status |
| --- | --- | --- |
| A child changes their own rules | The rules belong to root. Only `sterenn-parental-helper` changes them, after an administrator's password (polkit). On a child's account, the parents' window opens locked | Tested: boot test (`parental_checks`), `tests/check-helpers.sh` |
| A child goes past their screen time or logs in at bedtime | `sterenn-parental-daemon` counts the time, warns, then closes the sessions. PAM refuses a login (`login-check`), on the login screen, a text console and SSH. A full disk does not stop the count, nor does a console that says it is locked. systemd starts the service again when it hangs (`WatchdogSec=`), and no other account can hold a file it waits for | Tested: boot test (`parental_time_up_checks`), update test. Unit tests: full disk, console, watchdog (`parental_alive.rs`) |
| A child opens a shell on a text console, where the rules check no command | With "Apps validated by a parent", the console only opens for a child who may use a terminal. SSH too | Tested: boot test (`tests/vm-parental-checks.sh`), unit tests (`parental_daemon.rs`) |
| "Only warn" closes a session anyway | With `warn_only`, the session stays open and the time over is counted for the parents | Tested: boot test (`time_over_checks`) |
| An update or "Go back" loses the rules or the time used today | Rules and times stay in `/var`, read by every version. An older version keeps the rules it does not know. Those of a child whose account the version that starts does not have are set aside, and come back with the account. An account renamed keeps its rules, also when its home folder moves or when it is renamed again (its limits: `docs/architecture.md`, "Parental controls"). When a rules file is damaged, those of a new child apply, and the family check-up says so | Tested: update test, after the update, after going back and in the newer version again |
| A child changes the clock or the time zone | Both ask a parent's password (polkit). A clock behind does not reset the time used, and a wrong clock erases neither the time given nor the requests | Tested: boot test (time zone in `parental_checks`, clock in `tests/vm-parental-checks.sh`). Unit tests: clock behind (`parental_usage.rs`, `parental_requests_tests.rs`) |
| A child changes the date in the firmware settings while offline | Each date later than the one before counts as a new day. After an earlier date, the day goes on for 12 hours, and the time of the day left is kept for when its date comes back. The family check-up shows both once the date is right again | Out of scope beyond that (guide: set a firmware password). Unit tests: `parental_usage.rs` |
| A child goes around the web filter with another DNS server, encrypted DNS or a VPN | Per-child nftables rules refuse every DNS server but the child's own filter, another child's included, and the usual ports of encrypted DNS and VPNs. Encrypted DNS over the web is refused for the public servers known (`parental_web_filter.rs`, `parental_sites.rs`), not for one that nobody knows. When the filter does not answer, only the exceptions open. Adding a VPN connection asks a parent's password | Tested: boot test (`parental_checks`, `tests/vm-parental-checks.sh`) |
| A child uses the VPN of a browser, or an extension with one | With the web filter, Firefox, Zen, Floorp, Brave, Chrome and Chromium have policies for that child: no VPN, no VPN extension, no proxy nor DNS server of their own, no Tor windows. The files belong to root, and the service closes a browser that runs without them (`parental_browsers.rs`) | Tested: boot test (Firefox, `tests/vm-parental-checks.sh`), unit tests (`parental_browsers.rs`, `parental_browser_rules.rs`, `parental_watch.rs`) |
| With "Only allowed sites", a child opens a site that is not on the list | The child's filter gives no other address, and nftables refuses the rest. It also gives those that a well-known site of the list needs, our guide, and the libraries that many sites share, unless a parent blocked them. The browsers with policies open no page of the hosts among these where anyone can put one (`parental_sites::LOADED_ONLY`) | Tested: boot test (the filter), unit tests (`parental_sites_tests.rs`, `parental_browser_rules_tests.rs`). In a browser without these policies: out of scope |
| An app hides its traffic as web browsing (Tor Browser, a browser without such policies) | "Only allowed sites" stops it. So does "Apps validated by a parent", whose list warns about the browsers known for a VPN | Out of scope beyond that (guide) |
| A child runs a program they downloaded, copied or wrote | With "Apps validated by a parent", the service stops it as it starts: programs, and scripts given to an interpreter of the system it knows (shells, Python, Perl, awk, sed, m4..., `parental_policy.rs`). A USB stick is no exception. Neither is, without a terminal allowed, a program of the system told to load a file of the child by a variable or an option it knows, or by Python's folder in the account (`parental_loads.rs`), nor an editor or a tool that runs any code (vim, make, pip) or any program under its own name (`ld-linux`, `qemu-*-static`). While only the applications for school are kept, what the programs load is judged as the rest of the day. An option of another program that loads a file is not looked at | Tested: boot test (`parental_checks`, `tests/vm-parental-checks.sh`), unit tests (`parental_policy_tests.rs`, `parental_loads_tests.rs`) |
| A child's own shell settings run commands, or a program loads a plugin that its settings in the account name | Each program they start is checked, not what a shell or a program then loads into itself. All of it runs as the child: screen time, bedtime and the web filter hold | Out of scope beyond that (guide) |
| A child who can type commands (an allowed terminal) or write a launcher runs a program inside a sandbox: `bwrap`, or an allowed Flatpak's own | Screen time, bedtime and the web filter still hold, and the sandbox keeps the program from the rest of the system. The service does not judge what runs in it, nor whether a browser put there has its policies | Out of scope beyond that (guide: allow a terminal only if needed) |
| A child makes the history name other apps than those they used | The names come from the child's session, the time does not | Out of scope (guide) |
| An administrator follows another adult's use without their knowing | The account that gets rules is told so by a notification, once, with what the parents see. A new child gets it after the first steps tour | Tested: unit tests (`parental_told.rs`) |
| Another account reads in the list of processes which site a child was refused, what they asked, or which file or video someone downloads | Those words go to the programs on their standard input (`notice.rs`, `parental_requests.rs`, `downloads_sandbox.rs`), never on a command line. A video's folder, which has its title, is named there as the current folder | Tested: boot test (`parental_checks`, `video_checks`) |
| A child reads another child's screen time | Each child's file is readable by that child and the parents only | Tested: boot test (`parental_checks`) |
| A child guesses the parental code | Stored as a yescrypt hash. Wrong codes lead to a wait that grows, and never block a parent's password | Tested: unit tests (`parental_code.rs`, `parental_code_check.rs`) |
| Someone on the home network forges a parent's answer | Computers are linked with a one-time code (CPace). Answers are signed (Ed25519) and checked on the child's computer, and the link service holds no key that grants anything | Tested: unit tests (`family_cpace.rs`, `family_answers.rs`, `family_pairing.rs`, `family_link_tls.rs`) |
| A device on the home network announces false computers to link | The window names the computers found and can show a code here instead. A false one cannot prove the code, so it only fails | Tested: unit tests (`family_pairing.rs`) |
| An answer for today reaches the child's computer on a later day | It is dropped, and the request shows again to the parents | Tested: unit tests (`family_answers.rs`, `parental_links.rs`) |
| The link service, which talks to the network, is taken over | It has an account of its own and no key that grants anything. Root takes only regular files from its folders, of a limited size, and follows no link there. A device that holds its connections open does not keep the linked computers out | Tested: unit tests (`family_keys.rs`, `family_answers.rs`) |
| Someone on another network, in a school or a station, recognizes a linked computer | It announces a fixed number and answers on its port on every network. The handshake refuses anyone but the linked computers | Out of scope beyond that (guide, privacy page) |
| Someone edits an entry of the boot menu to get a root shell | The rescue mode opens one without a password, as root has none (`sterenn-rescue-shell`). While an account has rules, GRUB asks for a password that nobody has to edit an entry, and for none to start one (`parental_boot.rs`). Not done when another system's entry would then ask for it, or when the menu reads other files: the family check-up says so | Tested: unit tests, boot test, update and ISO install tests (the locked menu starts) |
| Someone starts the computer from a USB stick | Another system ignores the rules | Out of scope (guide: firmware password, no USB start) |

### The system

| Threat | What answers it | Status |
| --- | --- | --- |
| A tampered update | Installed systems accept only images signed with `cosign.pub`. A system installed without the check gets it turned on (`sterenn-signed-updates`) | Tested: boot test. The update test offers an image without a signature, which is refused |
| Someone who can write to the registry, but not sign, points a channel at an old version with known flaws, or at a development build | The same key signs every image, so `sterenn-bootc` also reads the version: a channel only gives a version of `testing`, at most 30 days older than the newest one that ran on this computer, which leaves room for a recall. An older one is a person's choice, by its date | Tested: `tests/check-update-versions.sh` |
| Someone who can write to the registry keeps a channel from moving, so that fixes no longer arrive | A weekly check fails when `stable` is over 15 days old. Update says so once no newer version has reached the computer for 8 weeks | Documented (maintaining.md) |
| A tampered or substituted live ISO | Its checksum is signed with the same key, and GitHub keeps its build provenance. The guide gives the commands | Documented (guide, "Check a download") |
| An app gains root | Apps never run as root. A few helpers, each behind its own polkit action, accept only the changes they list | Tested: `tests/check-helpers.sh`, and `build_files/99-tests.sh` fails on any new setuid program, polkit or D-Bus rule |
| A service listens on the network | The firewall is on, and only known services listen | Tested: boot test (network exposure) |
| Another account, a child's included, uses the AI assistant's model server on 127.0.0.1 | The server asks for a key that only its owner's account can read, new at each login. A program of another account that takes the port first is seen, and gets no key. Goose, once open, does not look again: should the server stop and such a program take its place, it could read what the person asks next, and the key changes after that. The assistant is never offered on a child's account | Tested: `tests/check-scripts.sh`, `tests/check-ai-assistant.sh` (each week, with the real server), unit test (`ai.rs`) |
| A lost or stolen computer | The installer can encrypt the disk | Tested: ISO install test (encrypted install) |
| A Fedora security fix reaches users late | Each image build installs the Fedora security fixes its base image lacks, and Fedora's newest kernel (on `sterenn-nvidia`, the newest one NVIDIA's modules are built for). `testing` is built every day and `stable` moves every week. A daily check (`fedora-fixes.yml`) opens an issue when a fix waits too long, and when the base image or the kernel stops moving | Documented (SECURITY.md) |
| A flaw in a package Sterenn OS ships unchanged | Fixed by its project, then shipped by the daily build | Out of scope (reported upstream, SECURITY.md) |
| Someone who knows a parent's password | They are a parent | Out of scope |
| Someone who knows a parent's old password starts the earlier version, which still accepts it | Each version keeps its own passwords. The next update replaces the earlier version | Out of scope beyond that (guide, "Change or reset a password") |

### The build and the release

| Threat | What answers it | Status |
| --- | --- | --- |
| A pull request or a build step publishes or signs an image | Only `main` reaches the signing key and the R2 keys (environment `release`), and only in the jobs that sign or publish, where no build or test step runs. Pull requests build and test only | Documented (maintaining.md, "Signing and secrets") |
| A change reaches `main` untested | The rule on `main` requires "All checks", which waits for every workflow of the commit and for CodeQL's result | Documented (maintaining.md, "The rule on main") |
| A compromised action or a workflow with too many rights | Actions are pinned by commit and updated by Renovate. Every workflow starts with no rights. actionlint, zizmor and OpenSSF Scorecard check them | Tested: lint on every pull request, weekly zizmor run |
| A secret committed by mistake | GitHub's secret scanning and push protection | Documented (maintaining.md, "Signing and secrets") |
| Someone who took over an account with write access types a value in the form of a workflow that makes it do something else | On `main`, each value must have the form expected before a step uses it (`.github/scripts/check-inputs.sh`). The run of another branch, whose workflows can differ, reaches neither the keys that sign and publish nor Mozilla's (environments `release` and `mozilla`) | Tested: `tests/check-release-steps.py` |
| A key that leaked keeps working for whoever has it | Keys are changed at once when they may have been seen, those of the ISO storage and of Mozilla once a year | Documented (maintaining.md, "The project's own keys and secrets") |
| An image not built by this repository's workflows reaches `stable` | `promote-stable.yml` moves `stable` only to images signed with `cosign.pub`. It also checks each image's build provenance (workflow, branch, commit) and stops when it is missing or does not match. Only a tag given by hand can go back to an image from before the provenance, with a warning | Tested: `promote-stable.yml` checks both images' signatures and provenance at each promotion |
| One of Fedora's two images, which their authors do not sign, is altered on its registry: the bootable one, or the one in which our programs are compiled | Before a build runs anything of it, each file is checked against the packages that Fedora's key signed, and none may be missing. The files and links that no package has are listed, with their content when it matters (`build_files/verify-base`), and the image's configuration may hold no command nor environment for our build but those listed. The build then uses the very image that was checked. Not covered: what is made from the packages when the image is built (caches, the compiled SELinux policy), which the later steps mostly make again, and another package of Fedora's or an earlier version of one, which Fedora signed too (its security fixes are installed before the image is finished). The checks that only ask Fedora's image a question, such as the version of a package, do not look at it first | Tested: `tests/check-verify-base.py`, and each image build |
| A cached build stage is altered by another workflow run on `main` | `main`'s image builds use a cached helper stage only when `build-helpers.yml` attested its digest under its cache key, and build any other one again | Tested: each image build of `main` (`.github/actions/helper-stage`) |
| A broken update reaches every computer | The update test, the ISO install tests and a family's journeys before `stable` moves, to a build at least 3 days old. "Go back" on each computer, which goes back by itself when a new version never shows its login screen (`sterenn-start-watch`). Two power cuts in a row before a new version's login screen has stood for 15 seconds count the same: the computer keeps the earlier version until the next one comes out | Tested: update test, ISO install test, `tests/check-start-watch.sh` |

## Why the protections hold

The tables above answer each threat on its own. This part says why the whole
holds: where trust changes, the rules that the design follows, and what
counters the usual flaws. With the tables, it is the project's assurance case.

### Where trust changes

| Boundary | What crosses it | What checks it |
| --- | --- | --- |
| An account and root | A request to a helper (`pkexec`) or to the socket of a service | polkit, which asks an administrator's password for what changes the system or another account. What needs none is only for the person at the computer: a child's requests, the parental code, the copies of the family backup that the person may read, switching accounts, looking for an update and downloading it, and for an administrator starting or stopping a backup. Then the helper, which takes only the changes it lists and checks each argument again |
| A child's account and the parental service | The programs they start, the names of the sites they open, their requests | The service, as root, from the rules that belong to root. What the child's session says only names things in the history |
| Another computer of the home | Lists of children, requests and answers | TLS 1.3 with the keys kept when the computers were linked, then the signature of each answer, checked by root |
| The web and a downloaded file | Links, pages, file names, contents | The download engine runs with the account's rights, never root's. The video tool and torrents run in a sandbox of their own |
| The registry and the computer | The image | The signature, then the version (`sterenn-bootc`) |
| A pull request and what is published | Code, dependencies | "All checks" before the merge. No key that signs or publishes is within reach before `main` |

### The rules the design follows

- **As few rights as possible**: apps run as the person who opens them. The
  parental controls, the web filter, the exchange with linked computers, the
  torrents and the video tool are services with the capabilities they need
  and the usual system calls of a service, no other. The last three, which
  read what strangers send, write in folders of their own alone. The other
  services of root have fewer limits, and most run for a moment only. Each job
  of a workflow declares its rights.
- **Refuse by default**: a helper refuses what it does not list, the firewall
  what no known service asked for, an installed system an image that is not
  signed. One exception is on purpose: when the check of a login fails by
  itself, the login goes on ([decisions.md](decisions.md#parental-controls)).
- **Check every time**: a program at each start, a signature at each answer
  and each update. An administrator's password holds for a few minutes where
  several changes go together, as polkit allows, never for a child's request.
- **Split the power**: the service that talks to the network holds no key
  that grants anything. The jobs that build an image cannot sign it.
- **Keep what runs as root small**: our Rust programs that do are built from
  `core/`, `pam/` and `keys/` alone, and the lint refuses any crate they name
  that is not on its list. The others are shell scripts of the image, which
  ShellCheck reads.
- **No secret in the design**: everything is in this repository. Only keys and
  passwords are secret.
- **Easy to use well**: updates install by themselves and their signature is
  checked, with nothing to turn on.

### The usual flaws

| Flaw | What counters it |
| --- | --- |
| Memory errors ([CWE-787](https://cwe.mitre.org/data/definitions/787.html), [CWE-416](https://cwe.mitre.org/data/definitions/416.html)) | Our programs are in Rust. Clippy refuses an `unsafe` block that does not say why it is sound. What a linked computer sends, the links and lists of downloads, the web filter's log and the files a child can write are fuzzed, with the address sanitizer too (`tests/fuzz`) |
| Commands made from someone's words ([CWE-78](https://cwe.mitre.org/data/definitions/78.html)) | Programs get a list of arguments. The few lines written for a shell hold nothing a person typed: setting names from the image's own list (`sterenn-migrate-defaults`). The helpers are tested with arguments made to pass for options or commands (`tests/check-helpers.sh`) |
| Links and paths that lead elsewhere ([CWE-22](https://cwe.mitre.org/data/definitions/22.html), [CWE-59](https://cwe.mitre.org/data/definitions/59.html)) | Where someone else can replace a file, root never follows a link in its place, and reads only a regular file, up to a limited size (`state_files.rs`, `parental_session.rs`). Names of downloads are cleaned (`downloads_files.rs`) |
| Input taken as it comes ([CWE-20](https://cwe.mitre.org/data/definitions/20.html)) | A name, an id, an address or a duration that does not have the form expected is refused, by the helpers, by what reads a linked computer's messages and by the workflows that a person starts |
| A right that nobody checked ([CWE-862](https://cwe.mitre.org/data/definitions/862.html)) | Each helper has its polkit action, and a socket asks the kernel which account speaks. The image build fails on any new setuid program, polkit or D-Bus rule (`build_files/99-tests.sh`) |
| Secrets in sight ([CWE-214](https://cwe.mitre.org/data/definitions/214.html), [CWE-798](https://cwe.mitre.org/data/definitions/798.html)) | Passwords and personal words go through the standard input. GitHub refuses a push that holds a known kind of secret |
| A service held up or flooded ([CWE-400](https://cwe.mitre.org/data/definitions/400.html)) | Limited sizes, numbers and waiting times. systemd starts the parental service again when it hangs |
| Home-made cryptography ([CWE-327](https://cwe.mitre.org/data/definitions/327.html)) | Ed25519, TLS 1.3 and yescrypt come from known libraries. CPace, which links two computers, follows its published draft on one of them (`family_cpace.rs`) |

## Changing this document

A change that touches a row (the rules' files, a helper, the filter, the
signing, the release) says in its pull request whether the row still
holds, and updates it. A new protection comes with its row, and its test
when it can have one.
