# Governance

Sterenn OS is a small independent project: not part of, affiliated with or
endorsed by the Fedora Project, Universal Blue, Bluefin or COSMIC.

## Who decides

The maintainers, the owners of the GitHub organization `sterenn-os`. They
review and merge pull requests, decide what the image ships and when
`stable` moves, and hold the accounts and keys listed in
[docs/maintaining.md](docs/maintaining.md#continuity).

## Members

The people with access to the organization's settings, the repository
secrets, the `release` and `mozilla` environments, the image signing key, the
domain and the ISO storage.

| Member | Role | Access |
| --- | --- | --- |
| [@Njal57](https://github.com/Njal57) | Maintainer, owner of the organization `sterenn-os` | All of the above, and the accounts listed in [docs/maintaining.md](docs/maintaining.md#continuity) |

Apps with write access to the repository:

- GitHub Actions. Each job gets only the rights it declares, and the jobs
  that sign and publish the images and the ISOs run in the `release`
  environment, which only `main` can use.
- Renovate, for dependency updates. It opens pull requests and merges the
  small ones once every check passes
  ([docs/architecture.md](docs/architecture.md#dependencies)).
- Claude, a coding assistant. It writes most changes at the maintainer's
  request, pushes branches and opens pull requests, and the maintainer
  decides what is merged. Its commits and the merges made from them name it
  (`Co-Authored-By`), and a check refuses a commit of its branches that does
  not.

This list is updated when someone's access changes.

## How decisions are made

- In the open, in issues, discussions and pull requests. A pull request is
  merged once every check is green, the image build and its virtual machine
  tests included, and a maintainer decides to merge it. With a second
  maintainer, the one who did not open it reviews it first.
- The people Sterenn OS is made for, families with children, come first: a
  change that makes the system harder to use for them needs a strong reason.
- Security problems are handled in private until they are fixed
  ([SECURITY.md](SECURITY.md)).
- Disagreements are settled by the maintainers, who say why.

## Becoming a maintainer

Someone who has contributed for a while and knows the steps of
docs/maintaining.md can be invited by an owner. Maintainers follow the
[code of conduct](CODE_OF_CONDUCT.md) like everyone else.

Before giving someone the right to merge, or access to a secret, a key or an
account, the owners look at the changes they had merged, how they work with
others, and whether they are who they say. The person starts with the least
access their work needs, with two-factor authentication on, and a pull
request adds them to the table above. Each further right gets the same review,
and so does an app.

## Changing this document

By pull request, merged by a maintainer.
