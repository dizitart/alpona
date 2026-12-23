# Security

Please report security problems privately through [GitHub's form](https://github.com/dizitart/alpona/security/advisories/new), not in a public issue.

Of most interest is anything that lets Alpona:

- remove or move a file the user did not see in the review, or one that is protected
- follow a link or a swapped folder to somewhere else, above all in a cleanup that runs as administrator
- run a program that a file on the disk chose
- change anything while Dry run is on
- install an update that did not come from this repository, or one that fails its checksum

Tell us the version (`alpona --version`), the system and the steps. Only the newest release gets fixes.
