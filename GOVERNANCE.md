# Governance

Sterenn OS is a small independent project: not part of, affiliated with or
endorsed by Fedora, Universal Blue, Bluefin or COSMIC.

## Who decides

The maintainers, the owners of the GitHub organization `sterenn-os`. They
review and merge pull requests, decide what the image ships and when
`stable` moves, and hold the accounts and keys listed in
[docs/maintaining.md](docs/maintaining.md#continuity).

## Members

The people with access to the project's sensitive resources: the
organization's settings, the repository secrets and the `release`
environment, the image signing key, the domain and the ISO storage.

| Member | Role | Access |
| --- | --- | --- |
| [@Njal57](https://github.com/Njal57) | Maintainer, owner of the organization `sterenn-os` | All of the above, the accounts listed in [docs/maintaining.md](docs/maintaining.md#continuity) included |

Apps with write access to the repository:

- GitHub Actions, through the workflows: each job gets only the rights it
  declares, and the jobs that sign and publish run in the `release`
  environment, which only `main` can use.
- Renovate: dependency updates, as pull requests that go through every
  check. It merges the small ones once they pass
  ([docs/architecture.md](docs/architecture.md#dependencies)).
- Claude: changes on branches and pull requests, made for the maintainer,
  who decides whether they are merged.

The list is updated whenever an access changes.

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

## Changing this document

By pull request, merged by a maintainer.
